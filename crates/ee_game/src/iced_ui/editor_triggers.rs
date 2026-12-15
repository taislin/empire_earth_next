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

use crate::screens::editor_form::MINIMAP_SIZE;
use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, PaletteList, ProbeWrap,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, Space, Stack};

use super::editor_subscreens::{self, help::HelpPopup, slider::EditorSliderInput};
use super::hud::{is_point_in_rects, MinimapSnapshot};
use super::scenario_editor::{self, EditorChromeAssets, ToolbarAction, CTL_TAB_BASE, RECT_BOTTOM_PANEL};
use super::theme::{self, DESIGN};
use crate::screens::editor_area::{AreaMode, TriggerArea};
use crate::screens::editor_ids::{
    EE_SCREENS_SE_ENTITY_GROUP_AREA, EE_SCREENS_SE_ENTITY_GROUP_CONDITION, EE_SCREENS_SE_ENTITY_GROUP_EFFECT,
    EE_SCREENS_SE_ENTITY_GROUP_OBJECT, EE_SCREENS_SE_ENTITY_GROUP_TRIGGER, EE_SCREENS_SE_TRIGGER_SCREEN_AREA,
    EE_SCREENS_SE_TRIGGER_SCREEN_CONDITION, EE_SCREENS_SE_TRIGGER_SCREEN_EFFECT, EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT,
    EE_SCREENS_SE_TRIGGER_SCREEN_TRIGGER, EE_SCREENS_SE_TRIGGER_TAB_AREA, EE_SCREENS_SE_TRIGGER_TAB_CONDITION,
    EE_SCREENS_SE_TRIGGER_TAB_EFFECT, EE_SCREENS_SE_TRIGGER_TAB_OBJECT, EE_SCREENS_SE_TRIGGER_TAB_TRIGGER,
};
use crate::screens::editor_object::{
    FilterState, ObjectCategory, ObjectChoice, ObjectFields, ObjectFilter, ObjectFlag, ObjectMode, ObjectNumber,
    ObjectPlayer, ObjectReference,
};
use crate::screens::editor_subscreens::{TriggerTypes, TypeChoice};
use crate::screens::editor_trigger::{
    ClauseEdit, StatementAction, TriggerFlag, TriggerOptions, TriggerRows, TriggerStatement,
};
use crate::screens::editor_trigger::{
    EE_SCREENS_SETR_FIRST_CONDITION_OPERATOR, EE_SCREENS_SETR_FIRST_EFFECT_OPERATOR,
    EE_SCREENS_SETR_REMOVE_FIRST_CONDITION, EE_SCREENS_SETR_REMOVE_FIRST_EFFECT,
    EE_SCREENS_SETR_REMOVE_SECOND_CONDITION, EE_SCREENS_SETR_REMOVE_SECOND_EFFECT,
    EE_SCREENS_SETR_SECOND_CONDITION_OPERATOR, EE_SCREENS_SETR_SECOND_EFFECT_OPERATOR,
};
use crate::screens::editor_tscreen::EffectText;
use crate::screens::editor_tscreen::TriggerPlayer;
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA, EE_SCREENS_SE_DEC_PRIORITY,
    EE_SCREENS_SE_DELETE_ENTRY, EE_SCREENS_SE_DUPLICATE_ENTRY, EE_SCREENS_SE_INC_PRIORITY, EE_SCREENS_SE_NEW_ENTRY,
    EE_SCREENS_SE_SELECT_NAME, EE_SCREENS_SE_SHOW_DEBUG_IDS,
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
pub const CTL_NAME_EDIT: u32 = 0x7db;
pub const CTL_TEXT_EDIT: u32 = 0x963;

// Trigger sub-screen controls (`editor_trigger.rs`, group 9)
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

// Condition & Effect type combo boxes and parameter controls (`editor_subscreens.rs`, groups 12 & 13)
pub const CTL_CONDITION_TYPE_COMBO: u32 = 0x8fd;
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
pub const CTL_CONDITION_COMBO_2: u32 = 0x935;
pub const CTL_CONDITION_SCEN_COMBO: u32 = 0x936;
pub const CTL_CONDITION_HOUR_SLIDER: u32 = 0x942;
pub const CTL_EFFECT_TYPE_COMBO: u32 = 0x961;
pub const CTL_EFFECT_NUM_EDIT: u32 = 0x979;
pub const CTL_EFFECT_AREA_RADIO: u32 = 0x988;
pub const CTL_EFFECT_PLAYER_COMBO: u32 = 0x992;
pub const CTL_EFFECT_ACTION_COMBO: u32 = 0x997;
pub const CTL_EFFECT_CHOICE: u32 = 0x99b;
pub const CTL_EFFECT_SCEN_COMBO: u32 = 0x99d;
pub const CTL_EFFECT_CHECK_0: u32 = 0x9b5;

// Object & Area controls (`editor_object.rs` & `editor_area.rs`, groups 10 & 11)
pub const CTL_OBJECT_UNITS_RADIO: u32 = 0x834;
pub const CTL_OBJECT_SPEC_RADIO: u32 = 0x835;
pub const CTL_OBJECT_UNIT_LIST: u32 = 0x836;
pub const CTL_OBJECT_MIN_EDIT: u32 = 0x837;
pub const CTL_OBJECT_OWNER_COMBO: u32 = 0x841;
pub const CTL_OBJECT_FAMILY: u32 = 0x842;
pub const CTL_OBJECT_CLASS: u32 = 0x843;
pub const CTL_OBJECT_NEAR_MODE: u32 = 0x849;
pub const CTL_OBJECT_NEAR_OBJECT: u32 = 0x854;
pub const CTL_OBJECT_ATTR_MIN: u32 = 0x84d;
pub const CTL_OBJECT_ATTR_MAX: u32 = 0x84c;
pub const CTL_OBJECT_PARENT: u32 = 0x859;
pub const CTL_AREA_MODE_COMBO: u32 = 0x898;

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
const IDS_NEW: u32 = crate::screens::editor_tscreen::EE_SCREENS_SETS_IDS_NEW;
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
const IDS_USE_PLAYER_ATTRIBUTE: u32 = 30336;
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
const IDS_DESCRIPTION: u32 = crate::screens::editor_tscreen::EE_SCREENS_SETS_IDS_DESCRIPTION;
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
const IDS_SELECT_CONTINENT_TILE: u32 = 30701;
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
    RightLabel,
    Edit,
    Combo,
    Check,
    Filter(FilterState),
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
    fn load_status(&mut self) -> String;
    fn ui_hidden(&mut self) -> bool;
    fn toolbar(&mut self) -> crate::screens::editor_tscreen::TriggerToolbar {
        crate::screens::editor_tscreen::TriggerToolbar::default()
    }
    fn trigger_rows(&mut self) -> TriggerRows {
        Default::default()
    }
    fn trigger_statement(&mut self) -> Option<TriggerStatement> {
        None
    }
    fn trigger_types(&mut self) -> TriggerTypes {
        TriggerTypes::default()
    }
    fn object_fields(&mut self) -> ObjectFields {
        Default::default()
    }
    fn object_mode(&mut self) -> Option<ObjectMode> {
        None
    }
    fn trigger_options(&mut self) -> TriggerOptions {
        TriggerOptions::default()
    }
    fn trigger_draft(&mut self) -> crate::screens::editor_tscreen::TriggerDraft {
        Default::default()
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        crate::screens::editor_tscreen::TriggerEntries::default()
    }
    fn area_state(&mut self) -> TriggerArea {
        TriggerArea::default()
    }
    fn active_sub_index(&mut self) -> Option<usize> {
        None
    }
    fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> MinimapSnapshot {
        MinimapSnapshot::default()
    }
    /// The editor form's help label as the toolkit shows it (none while hidden).
    fn help_popup(&mut self) -> Option<HelpPopup> {
        None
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
    pub area_mode_labels: [String; 3],
    pub area_center_label: String,
    pub ui_hidden: bool,
    pub hide_ui_label: String,
    /// The effect palette's "All" chip, filter box placeholder and no-match line (string table).
    pub palette_all_label: String,
    pub palette_filter_placeholder: String,
    pub palette_empty_label: String,
    pub show_debug_ids: bool,
    pub alpha_sort_visible: bool,
    pub built_in_entry: bool,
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
    condition_preview: Option<Vec<PropertyRow>>,
    // Effect & Action sub-screen state
    pub effect_type: EffectType,
    pub action_palette: Vec<PaletteItem>,
    pub selected_action: Option<u32>,
    pub effect_props: Vec<PropertyRow>,
    pub effect_target_pages: [u32; 4],
    // Object sub-screen state
    pub object_select_on_map: bool,
    pub object_props: Vec<PropertyRow>,
    pub selected_map_units: Vec<String>,
    // Area sub-screen state
    pub area_mode: AreaMode,
    pub area_props: Vec<PropertyRow>,
    pub has_live_entries: bool,
    pub status_text: String,
    /// The editor form's help label, while it shows.
    pub help_popup: Option<HelpPopup>,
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

impl Snapshot {
    pub fn operator_label(&self, op: LogicalOp) -> &str {
        self.operator_labels[op.index()].as_str()
    }

    /// Reads the live trigger workbench state from `host`. Empty live lists stay empty (no demo/placeholder data).
    pub fn read(host: &mut impl EditorTriggersHost) -> Self {
        let active_sub = detect_active_sub(host);
        let tab_labels = core::array::from_fn(|i| {
            let sub = TriggerSubScreen::ALL[i];
            tr(host, sub.string_id())
        });
        let new_label = tr(host, IDS_NEW);
        let duplicate_label = tr(host, IDS_DUPLICATE);
        let delete_label = tr(host, IDS_DELETE);
        let name_label = tr(host, IDS_NAME);
        let description_label = tr(host, IDS_DESCRIPTION);
        let no_area_selected_label = tr(host, IDS_NO_AREA_SELECTED);
        let statement_label = tr(host, IDS_TRIGGER_STATEMENT);
        let if_label = tr(host, IDS_IF);
        let then_label = tr(host, IDS_THEN);
        let not_label = tr(host, IDS_NOT);
        let remove_label = tr(host, IDS_DEL);
        let operator_labels = LogicalOp::ALL.map(|op| tr(host, op.string_id()));
        let condition_title = tr(host, IDS_TYPE_OF_CONDITION);
        let condition_type_labels = core::array::from_fn(|i| tr(host, IDS_TRIGGER_CONDITION_TYPE_FIRST + i as u32));
        let effect_title = tr(host, IDS_TYPE_OF_EFFECT);
        let effect_type_labels = core::array::from_fn(|i| tr(host, IDS_TRIGGER_EFFECT_TYPE_FIRST + i as u32));
        let object_details_label = tr(host, IDS_OBJECT_DETAILS);
        let object_mode_labels = [tr(host, IDS_SELECT_ON_MAP), tr(host, IDS_OBJECT_SPEC)];
        let area_title_label = tr(host, IDS_SELECT_AREA_TYPE);
        let area_mode_labels =
            [IDS_SELECT_RECT_AREA, IDS_SELECT_CONTINENT_TILE, IDS_SELECT_TOWN_TILE].map(|id| tr(host, id));
        let area_center_label = tr(host, IDS_CENTER_CAMERA);

        let ui_hidden = host.ui_hidden();
        let hide_ui_label = tr(host, IDS_HIDE_UI);
        let palette_all_label = tr(host, IDS_ALL);
        let palette_filter_placeholder = tr(host, IDS_FILTER);
        let palette_empty_label = tr(host, IDS_NONE);
        let toolbar = host.toolbar();
        let show_debug_ids = toolbar.show_debug_ids;

        let entries = host.trigger_entries();
        let has_live_entries = !entries.names.is_empty();
        let entry_tree: Vec<TreeNode> =
            entries.names.iter().enumerate().map(|(i, label)| TreeNode::leaf(i as u32 + 1, label.clone())).collect();
        let selected_entry = entries.selected.filter(|&i| (i as usize) < entry_tree.len()).map(|i| i + 1);
        let has_sel = has_live_entries && selected_entry.is_some();
        let alpha_sort_visible = toolbar.alpha_sort_visible;
        let types = host.trigger_types();
        let built_in_entry = match active_sub {
            TriggerSubScreen::Conditions => types.condition == 0,
            TriggerSubScreen::Effects => types.effect == 0,
            _ => false,
        };
        let duplicate_visible = has_sel && !built_in_entry;
        let delete_visible = has_sel && !built_in_entry;
        let description_visible = toolbar.description_visible || (has_sel && active_sub != TriggerSubScreen::Objects);
        let area = host.area_state();
        let area_no_selection_visible = area.no_selection_visible;
        let draft = host.trigger_draft();
        let entry_name = String::from_utf8_lossy(&draft.name).into_owned();
        let entry_description = String::from_utf8_lossy(&draft.description).into_owned();
        let rows = host.trigger_rows();
        let mut detail_controls = Vec::new();
        if active_sub == TriggerSubScreen::Triggers && has_sel {
            if let Some(statement) = host.trigger_statement() {
                append_statement(host, &statement, &mut detail_controls);
                append_clauses(&rows, &statement, &operator_labels, &mut detail_controls);
            }
        }
        let options = host.trigger_options();
        if active_sub == TriggerSubScreen::Triggers && options.visible {
            append_trigger_options(host, &options, &mut detail_controls);
        }
        let object_fields = host.object_fields();
        let object_mode = host.object_mode();
        let object_select_on_map = object_mode.unwrap_or_default() == ObjectMode::Map;
        if active_sub == TriggerSubScreen::Objects && has_sel && object_mode.is_some() {
            for (id, i, y) in [(CTL_OBJECT_UNITS_RADIO, 0, 504.0), (CTL_OBJECT_SPEC_RADIO, 1, 524.0)] {
                detail_controls.insert(
                    i,
                    DetailControl {
                        id,
                        kind: DetailControlKind::Radio,
                        rect: [329.0, y, 528.0, y + 19.0],
                        text: object_mode_labels[i].clone(),
                        checked: object_select_on_map == (i == 0),
                        centered: false,
                        lines: Vec::new(),
                        selected: None,
                        thumb: None,
                    },
                );
            }
        }
        if active_sub == TriggerSubScreen::Objects && has_sel {
            if object_mode.is_some() {
                append_object_fields(host, &mut detail_controls, object_select_on_map, &object_fields);
            }
            append_object_labels(host, &mut detail_controls);
        }

        let trigger_props = read_trigger_props(host, &options, &entry_name, &entry_description);
        let trigger_conditions = read_trigger_conditions(&rows);
        let trigger_effects = read_trigger_effects(&rows);

        let condition_type = match types.condition {
            0 => ConditionType::AlwaysTrue,
            1 => ConditionType::Object,
            id => ConditionType::from_combo_index((id - 2) as usize),
        };
        if active_sub == TriggerSubScreen::Conditions && has_sel {
            for (index, caption) in draft.condition_captions.items.iter().enumerate() {
                if caption.visible {
                    detail_controls.push(DetailControl {
                        id: 0x906 + index as u32,
                        kind: DetailControlKind::Label,
                        rect: caption.rect.map(|v| v as f32),
                        text: caption.text(draft.hour.value(), |id| tr(host, id)),
                        checked: false,
                        centered: index == 2,
                        lines: Vec::new(),
                        selected: None,
                        thumb: None,
                    });
                }
            }
            let player_rects: &[[f32; 4]] = match condition_type {
                ConditionType::PlayerAttribute if draft.compare_player_attribute => {
                    &[[4.0, 646.0, 153.0, 665.0], [506.0, 646.0, 655.0, 665.0]]
                }
                ConditionType::PlayerAttribute | ConditionType::PlayerTechnology => &[[4.0, 646.0, 153.0, 665.0]],
                ConditionType::PlayerDiplomacy => &[[4.0, 666.0, 153.0, 685.0], [163.0, 666.0, 312.0, 685.0]],
                _ => &[],
            };
            for (index, &rect) in player_rects.iter().enumerate() {
                let selected = draft.condition_players.lines[index].map(|v| v as usize);
                let lines = player_labels(host, draft.condition_players.list());
                let text = selected.and_then(|i| lines.get(i)).cloned().unwrap_or_default();
                detail_controls.push(DetailControl {
                    id: CTL_CONDITION_PLAYER_COMBO + index as u32,
                    kind: DetailControlKind::Combo,
                    rect,
                    text,
                    checked: false,
                    centered: false,
                    lines,
                    selected,
                    thumb: None,
                });
            }
            for (index, choice) in draft.choices.iter().enumerate() {
                if !choice.visible {
                    continue;
                }
                let text = choice.selected.and_then(|i| choice.lines.get(i)).cloned().unwrap_or_default();
                detail_controls.push(DetailControl {
                    id: CTL_CONDITION_COMBO_0 + index as u32,
                    kind: DetailControlKind::Combo,
                    rect: choice.rect.map(|v| v as f32),
                    text,
                    checked: false,
                    centered: false,
                    lines: choice.lines.to_vec(),
                    selected: choice.selected,
                    thumb: None,
                });
            }
            if condition_type == ConditionType::TriggerAttribute {
                let target = &draft.condition_trigger;
                detail_controls.push(DetailControl {
                    id: CTL_CONDITION_SCEN_COMBO,
                    kind: DetailControlKind::Combo,
                    rect: [14.0, 666.0, 304.0, 684.0],
                    text: String::from_utf8_lossy(target.name()).into_owned(),
                    checked: false,
                    centered: false,
                    lines: target.lines(),
                    selected: target.selected,
                    thumb: None,
                });
            }
            let checks: &[(u32, f32, f32, f32)] = match condition_type {
                ConditionType::TriggerAttribute => {
                    &[(IDS_IS_ON, 314.0, 666.0, 100.0), (IDS_HAS_FIRED, 314.0, 695.0, 100.0)]
                }
                ConditionType::GameAttribute => &[
                    (IDS_DIFFICULTY_LEVEL_AT, 14.0, 646.0, 200.0),
                    (IDS_ELAPSED_TIME_IS, 224.0, 646.0, 200.0),
                    (IDS_HOUR_AT_LEAST, 433.0, 646.0, 200.0),
                ],
                _ => &[],
            };
            for (index, &(label, x, y, width)) in checks.iter().enumerate() {
                detail_controls.push(DetailControl {
                    id: CTL_CONDITION_CHECK_0 + index as u32,
                    kind: DetailControlKind::Check,
                    rect: [x, y, x + width - 1.0, y + 19.0],
                    text: tr(host, label),
                    checked: draft.condition_checks[index],
                    centered: false,
                    lines: Vec::new(),
                    selected: None,
                    thumb: None,
                });
            }
            if condition_type == ConditionType::GameAttribute && draft.condition_checks[2] {
                detail_controls.push(DetailControl {
                    id: CTL_CONDITION_HOUR_SLIDER,
                    kind: DetailControlKind::Slider,
                    rect: [493.0, 668.0, 592.0, 687.0],
                    text: String::new(),
                    checked: false,
                    centered: false,
                    lines: Vec::new(),
                    selected: None,
                    thumb: Some(draft.hour.thumb()),
                });
            }
            if condition_type == ConditionType::PlayerAttribute {
                for (id, label, y, checked) in [
                    (CTL_CONDITION_USE_AMOUNT, IDS_USE_AMOUNT, 646.0, !draft.compare_player_attribute),
                    (CTL_CONDITION_USE_ATTR, IDS_USE_PLAYER_ATTRIBUTE, 670.0, draft.compare_player_attribute),
                ] {
                    detail_controls.push(DetailControl {
                        id,
                        kind: DetailControlKind::Radio,
                        rect: [352.0, y, 501.0, y + 19.0],
                        text: tr(host, label),
                        checked,
                        centered: false,
                        lines: Vec::new(),
                        selected: None,
                        thumb: None,
                    });
                }
            }
            let mut field = |id, rect, text| {
                detail_controls.push(DetailControl {
                    id,
                    kind: DetailControlKind::Edit,
                    rect,
                    text,
                    checked: false,
                    centered: false,
                    lines: Vec::new(),
                    selected: None,
                    thumb: None,
                })
            };
            match condition_type {
                ConditionType::ChatMessage => field(
                    CTL_CONDITION_CHAT_EDIT,
                    [14.0, 641.0, 304.0, 661.0],
                    String::from_utf8_lossy(&draft.chat).into_owned(),
                ),
                ConditionType::PlayerAttribute if !draft.compare_player_attribute => {
                    field(CTL_CONDITION_NUM_EDIT, [506.0, 646.0, 565.0, 665.0], draft.condition_numbers[0].to_string());
                }
                ConditionType::GameAttribute if draft.condition_checks[1] => {
                    field(CTL_CONDITION_NUM_EDIT, [264.0, 691.0, 323.0, 710.0], draft.condition_numbers[0].to_string());
                    field(
                        CTL_CONDITION_NUM_EDIT_1,
                        [334.0, 691.0, 393.0, 710.0],
                        draft.condition_numbers[1].to_string(),
                    );
                }
                _ => {}
            }
        }
        let condition_preview =
            (active_sub != TriggerSubScreen::Conditions).then(|| read_condition_preview(host, condition_type, &draft));
        let effect_type = EffectType::from_combo_index(types.effect.saturating_sub(1) as usize);
        let effect_category = effect_type_labels[effect_type.combo_index() as usize].clone();
        let actions = &draft.effect_choices[0];
        let action_palette: Vec<PaletteItem> = actions
            .lines
            .iter()
            .enumerate()
            .map(|(i, label)| {
                PaletteItem::new(i as u32, effect_category.clone(), String::from_utf8_lossy(label).into_owned())
            })
            .collect();
        let selected_action = actions.selected;
        if active_sub == TriggerSubScreen::Effects && has_sel && draft.effect_amount.visible {
            detail_controls.push(DetailControl {
                id: CTL_EFFECT_NUM_EDIT,
                kind: DetailControlKind::Edit,
                rect: draft.effect_amount.rect(),
                text: draft.effect_amount.text.to_string(),
                checked: false,
                centered: false,
                lines: Vec::new(),
                selected: None,
                thumb: None,
            });
        }
        if active_sub == TriggerSubScreen::Effects && has_sel {
            for (index, caption) in draft.effect_captions.iter().enumerate() {
                if caption.visible {
                    detail_controls.push(DetailControl {
                        id: 0x96a + index as u32,
                        kind: if caption.alignment == Some(crate::screens::editor_effects::AL_RIGHT) {
                            DetailControlKind::RightLabel
                        } else {
                            DetailControlKind::Label
                        },
                        rect: caption.rect.map(|v| v as f32),
                        text: String::from_utf8_lossy(&caption.text).into_owned(),
                        centered: caption.alignment == Some(crate::screens::editor_effects::AL_CENTER),
                        checked: false,
                        selected: None,
                        lines: Vec::new(),
                        thumb: None,
                    });
                }
            }
            if draft.military.visible {
                use crate::screens::editor_tscreen::military::{FIRST, RECTS};
                for (index, rect) in RECTS.into_iter().enumerate() {
                    detail_controls.push(DetailControl {
                        id: FIRST + index as u32,
                        kind: DetailControlKind::List,
                        rect,
                        text: String::new(),
                        checked: false,
                        centered: false,
                        lines: draft.military.lines(index),
                        selected: None,
                        thumb: None,
                    });
                }
            }
            for (index, slider) in draft.effect_sliders.iter().enumerate() {
                if slider.visible {
                    detail_controls.push(DetailControl {
                        id: crate::screens::editor_tscreen::sliders::FIRST + index as u32,
                        kind: DetailControlKind::Slider,
                        rect: slider.track.rect.map(|n| n as f32),
                        text: String::new(),
                        checked: false,
                        centered: false,
                        lines: Vec::new(),
                        selected: None,
                        thumb: Some(slider.track.thumb()),
                    });
                }
            }
            for (index, field) in draft.effect_radios.iter().enumerate() {
                if field.visible {
                    detail_controls.push(DetailControl {
                        id: CTL_EFFECT_AREA_RADIO + index as u32,
                        kind: DetailControlKind::Radio,
                        rect: field.bounds.map(|v| v as f32),
                        text: tr(host, field.label),
                        checked: field.checked,
                        centered: false,
                        lines: Vec::new(),
                        selected: None,
                        thumb: None,
                    });
                }
            }
            for (index, field) in draft.effect_checks.iter().enumerate() {
                let Some(rect) = field.bounds else { continue };
                detail_controls.push(DetailControl {
                    id: CTL_EFFECT_CHECK_0 + index as u32,
                    kind: DetailControlKind::Check,
                    rect: rect.map(|v| v as f32),
                    text: field.label.map(|id| tr(host, id)).unwrap_or_default(),
                    checked: field.checked,
                    centered: false,
                    lines: Vec::new(),
                    selected: None,
                    thumb: None,
                });
            }
            for field in EffectText::ALL {
                let edit = &draft.effect_text[field as usize];
                if edit.visible {
                    detail_controls.push(DetailControl {
                        id: field.id(),
                        kind: DetailControlKind::Edit,
                        rect: edit.rect.map(|v| v as f32),
                        text: String::from_utf8_lossy(&edit.text).into_owned(),
                        checked: false,
                        centered: false,
                        lines: Vec::new(),
                        selected: None,
                        thumb: None,
                    });
                }
            }
            for (id, choice) in
                (CTL_EFFECT_ACTION_COMBO..).zip(draft.effect_choices.iter().chain(draft.effect_targets.choices.iter()))
            {
                let Some(rect) = choice.bounds else { continue };
                detail_controls.push(DetailControl {
                    id,
                    kind: DetailControlKind::Combo,
                    rect: rect.map(|v| v as f32),
                    text: String::from_utf8_lossy(choice.text()).into_owned(),
                    checked: false,
                    centered: false,
                    lines: choice.lines.iter().map(|v| String::from_utf8_lossy(v).into_owned()).collect(),
                    selected: choice.selected.map(|v| v as usize),
                    thumb: None,
                });
            }
            for (index, picker) in draft.effect_players.iter().enumerate().filter(|(_, picker)| picker.visible) {
                let selected = picker.line.map(|v| v as usize);
                let lines = player_labels(host, picker.list());
                detail_controls.push(DetailControl {
                    id: CTL_EFFECT_PLAYER_COMBO + index as u32,
                    kind: DetailControlKind::Combo,
                    rect: picker.rect(),
                    text: selected.and_then(|i| lines.get(i)).cloned().unwrap_or_default(),
                    checked: false,
                    centered: false,
                    lines,
                    selected,
                    thumb: None,
                });
            }
        }
        let effect_props = read_effect_props(host, effect_type, &draft);

        let object_props = read_object_props(host, &object_fields, object_mode.is_some());
        let selected_map_units = object_fields.unit_labels.to_vec();

        let area_props = read_area_props(area.rectangle, area.point, area.flags());

        let help_popup = host.help_popup();
        let status_text = {
            let load = host.load_status();
            if !load.is_empty() {
                load
            } else if active_sub == TriggerSubScreen::Areas && area_no_selection_visible {
                no_area_selected_label.clone()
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
            built_in_entry,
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
            condition_preview,
            effect_type,
            action_palette,
            selected_action,
            effect_props,
            effect_target_pages: draft.effect_targets.pages,
            object_select_on_map,
            object_props,
            selected_map_units,
            area_mode: area.mode,
            area_props,
            has_live_entries,
            status_text,
            help_popup,
            minimap: host.minimap(MINIMAP_SIZE, MINIMAP_SIZE),
        }
    }
}

fn object_combo_key(id: u32) -> Option<&'static str> {
    match id {
        CTL_OBJECT_OWNER_COMBO => Some("et_obj_owner"),
        0x84f => Some("et_obj_visible_player"),
        0x853 => Some("et_obj_selected_player"),
        CTL_OBJECT_FAMILY => Some("et_obj_family"),
        CTL_OBJECT_CLASS => Some("et_obj_class"),
        CTL_OBJECT_PARENT => Some("et_obj_parent"),
        0x847 => Some("et_obj_area_name"),
        CTL_OBJECT_NEAR_OBJECT => Some("et_obj_near_name"),
        CTL_OBJECT_NEAR_MODE => Some("et_obj_proximity"),
        0x84b => Some("et_obj_attribute_kind"),
        0x851 => Some("et_obj_action"),
        _ => None,
    }
}

fn object_number(id: u32) -> Option<ObjectNumber> {
    match id {
        CTL_OBJECT_MIN_EDIT => Some(ObjectNumber::Minimum),
        0x838 => Some(ObjectNumber::Maximum),
        CTL_OBJECT_ATTR_MIN => Some(ObjectNumber::AttributeMin),
        CTL_OBJECT_ATTR_MAX => Some(ObjectNumber::AttributeMax),
        _ => None,
    }
}

fn object_players(host: &mut impl EditorTriggersHost, fields: &ObjectFields, role: ObjectPlayer) -> Vec<String> {
    player_labels(host, role.list(fields))
}

fn player_labels(host: &mut impl EditorTriggersHost, list: crate::screens::editor_players::PlayerList) -> Vec<String> {
    (0..list.len())
        .map(|row| String::from_utf8_lossy(&list.label(row, |id| host.string(id).into_bytes())).into_owned())
        .collect()
}

fn append_object_fields(
    host: &mut impl EditorTriggersHost,
    controls: &mut Vec<DetailControl>,
    on_map: bool,
    fields: &ObjectFields,
) {
    use DetailControlKind as K;
    let has_attr = fields.filters[ObjectFilter::Attribute as usize] != FilterState::Off;
    let font = if fields.font_height == 0 { 16.0 } else { fields.font_height as f32 };
    if on_map {
        controls.push(DetailControl {
            id: CTL_OBJECT_UNIT_LIST,
            kind: K::List,
            rect: [589.0, 458.0 + font, 788.0, 571.0 + 2.0 * font],
            text: String::new(),
            checked: false,
            centered: false,
            lines: fields.unit_labels.to_vec(),
            selected: fields.unit_line,
            thumb: None,
        });
    }
    let mut dropdown = |lines: Vec<String>, id, rect, value: Option<u32>| {
        let selected = value.map(|line| line as usize);
        controls.push(DetailControl {
            id,
            kind: K::Combo,
            rect,
            text: selected.and_then(|line| lines.get(line)).cloned().unwrap_or_default(),
            checked: false,
            centered: false,
            lines,
            selected,
            thumb: None,
        });
    };
    for (role, id, x, y, width, shown) in [
        (ObjectPlayer::Owner, CTL_OBJECT_OWNER_COMBO, 589.0, 458.0 + font, 200.0, !on_map),
        (
            ObjectPlayer::VisibleBy,
            0x84f,
            508.0,
            616.0,
            150.0,
            fields.filters[ObjectFilter::VisibleBy as usize] != FilterState::Off,
        ),
        (
            ObjectPlayer::SelectedBy,
            0x853,
            508.0,
            688.0,
            150.0,
            fields.filters[ObjectFilter::SelectedBy as usize] != FilterState::Off,
        ),
    ] {
        if shown {
            dropdown(
                object_players(host, fields, role),
                id,
                [x, y, x + width - 1.0, y + 19.0],
                fields.player_lines[role as usize],
            );
        }
    }
    if !on_map {
        for (id, list, y) in [
            (CTL_OBJECT_FAMILY, &fields.families, 480.0 + 2.0 * font),
            (CTL_OBJECT_CLASS, &fields.classes, 502.0 + 3.0 * font),
        ] {
            dropdown(list.labels(), id, [589.0, y, 788.0, y + 19.0], Some(list.line as u32));
        }
    }
    let parent_y = 524.0 + 4.0 * font;
    for (reference, id, rect, shown) in [
        (ObjectReference::Parent, CTL_OBJECT_PARENT, [589.0, parent_y, 788.0, parent_y + 19.0], !on_map),
        (
            ObjectReference::Area,
            0x847,
            [114.0, 616.0, 383.0, 635.0],
            fields.filters[ObjectFilter::Area as usize] != FilterState::Off,
        ),
        (
            ObjectReference::Near,
            CTL_OBJECT_NEAR_OBJECT,
            [114.0, 652.0, 383.0, 671.0],
            fields.filters[ObjectFilter::Near as usize] != FilterState::Off,
        ),
    ] {
        if shown {
            dropdown(reference.names(fields).to_vec(), id, rect, fields.references[reference as usize]);
        }
    }
    let mut choice =
        |field: ObjectChoice, id, rect, value| dropdown(field.labels(|entry| host.string(entry)), id, rect, value);
    // The original Iced view laid out the proximity selector and Has Attribute check itself
    // because they shared IDs with hidden controls. Keep their full 80 and 110 pixel widths.
    choice(ObjectChoice::Proximity, CTL_OBJECT_NEAR_MODE, [27.0, 652.0, 107.0, 671.0], Some(fields.proximity));
    if has_attr {
        choice(ObjectChoice::Attribute, 0x84b, [4.0, 708.0, 228.0, 727.0], Some(fields.attribute));
    }
    if fields.filters[ObjectFilter::HasState as usize] != FilterState::Off {
        choice(ObjectChoice::State, 0x851, [508.0, 652.0, 657.0, 671.0], fields.state_line);
    }
    let mut add = |id, kind, rect, text, checked| {
        controls.push(DetailControl {
            id,
            kind,
            rect,
            text,
            checked,
            centered: false,
            lines: Vec::new(),
            selected: None,
            thumb: None,
        })
    };
    for filter in ObjectFilter::ALL {
        let rect = match filter {
            ObjectFilter::Area => [4.0, 616.0, 103.0, 635.0],
            ObjectFilter::Near => [4.0, 652.0, 25.0, 671.0],
            ObjectFilter::Attribute => [4.0, 688.0, 114.0, 708.0],
            ObjectFilter::VisibleBy => [404.0, 616.0, 503.0, 635.0],
            ObjectFilter::HasState => [404.0, 652.0, 503.0, 671.0],
            ObjectFilter::SelectedBy => [404.0, 688.0, 503.0, 707.0],
        };
        let state = fields.filters[filter as usize];
        add(
            filter.id(),
            K::Filter(state),
            rect,
            filter.label().map(|id| tr(host, id)).unwrap_or_default(),
            state != FilterState::Off,
        );
    }
    if !on_map {
        add(
            0x844,
            K::Check,
            [379.0, 545.0, 478.0, 564.0],
            tr(host, crate::screens::editor_object::IDS_DYNAMIC),
            fields.dynamic,
        );
        let y = 567.0 + font;
        add(CTL_OBJECT_MIN_EDIT, K::Edit, [341.0, y, 390.0, y + font + 5.0], fields.counts.min.to_string(), false);
        add(0x838, K::Edit, [441.0, y, 490.0, y + font + 5.0], fields.counts.max.to_string(), false);
    }
    if has_attr {
        add(CTL_OBJECT_ATTR_MIN, K::Edit, [243.0, 708.0, 287.0, 727.0], fields.attributes.min.to_string(), false);
        add(CTL_OBJECT_ATTR_MAX, K::Edit, [293.0, 708.0, 337.0, 727.0], fields.attributes.max.to_string(), false);
        add(0x857, K::Check, [343.0, 708.0, 362.0, 727.0], String::new(), fields.percent);
    }
}

/// Each caption follows its field's visibility. Use the original editor font height reflected
/// in the first field's position so scaled and translated screens follow the same layout.
fn append_object_labels(host: &mut impl EditorTriggersHost, controls: &mut Vec<DetailControl>) {
    use crate::screens::editor_object as obj;
    let font = controls
        .iter()
        .find(|c| matches!(c.id, CTL_OBJECT_OWNER_COMBO | CTL_OBJECT_UNIT_LIST))
        .map_or(16.0, |c| c.rect[1] - 458.0);
    let fields = controls.len();
    for i in 0..fields {
        let control = &controls[i];
        let [x, y, right, _] = control.rect;
        let (id, resource, rect) = match control.id {
            CTL_OBJECT_MIN_EDIT => (0x839, obj::IDS_MIN, [329.0, 566.0, 403.0, y - 2.0]),
            0x838 => (0x83a, obj::IDS_MAX, [429.0, 566.0, 503.0, y - 2.0]),
            CTL_OBJECT_OWNER_COMBO => (0x83e, obj::IDS_OWNER, [x, y - font, right, y - 1.0]),
            CTL_OBJECT_FAMILY => (0x83e, obj::EE_SCREENS_SEOB_IDS_FAMILY, [x, y - font, right, y - 1.0]),
            CTL_OBJECT_CLASS => (0x83e, obj::IDS_CLASS, [x, y - font, right, y - 1.0]),
            CTL_OBJECT_PARENT => {
                (0x83e, obj::EE_SCREENS_SEOB_IDS_TRIGGER_EDITOR_USE_OBJECT, [x, y - font, right, y - 1.0])
            }
            CTL_OBJECT_UNIT_LIST => (0x845, obj::EE_SCREENS_SEOB_IDS_UNIT_SELECTED_LIST, [x, y - font, right, y - 1.0]),
            CTL_OBJECT_ATTR_MIN => (0x84b, obj::IDS_MIN, [x, y - 20.0, right, y - 1.0]),
            CTL_OBJECT_ATTR_MAX => (0x84d, obj::IDS_MAX, [x, y - 20.0, right, y - 1.0]),
            0x857 => (0x856, 0, [x, y - 20.0, right, y - 1.0]),
            _ => continue,
        };
        controls.push(DetailControl {
            id,
            kind: DetailControlKind::Label,
            rect,
            text: if resource == 0 { "%".into() } else { tr(host, resource) },
            centered: false,
            checked: false,
            lines: Vec::new(),
            selected: None,
            thumb: None,
        });
    }
}

fn detect_active_sub(host: &mut impl EditorTriggersHost) -> TriggerSubScreen {
    host.active_sub_index().and_then(TriggerSubScreen::from_screen_index).unwrap_or(TriggerSubScreen::Triggers)
}

/// Reproduce the two visible clauses of each kind, including their original geometry.
fn append_statement(
    host: &mut impl EditorTriggersHost,
    statement: &TriggerStatement,
    controls: &mut Vec<DetailControl>,
) {
    use DetailControlKind as K;
    let mut add = |id, kind, x, y, width: f32, text, centered| {
        controls.push(DetailControl {
            id,
            kind,
            rect: [x, y, x + width - 1.0, y + 19.0],
            text,
            checked: false,
            centered,
            lines: Vec::new(),
            selected: None,
            thumb: None,
        })
    };
    add(0x9c4, K::Label, 3.0, 664.0, 40.0, tr(host, IDS_IF), true);
    add(0x9c5, K::Label, 3.0, 711.0, 40.0, tr(host, IDS_THEN), true);
    add(0x9c6, K::Label, 0.0, 616.0, 150.0, tr(host, IDS_TRIGGER_STATEMENT), false);
    let del = tr(host, IDS_DEL);
    for (window, y, header, label, remove, previous, header_text, noun) in [
        (
            statement.conditions,
            641.0,
            0x9c9,
            0x9e4,
            EE_SCREENS_SETR_REMOVE_FIRST_CONDITION,
            CTL_TRIGGER_COND_PREV,
            IDS_NOT,
            IDS_TAB_CONDITION,
        ),
        (
            statement.effects,
            689.0,
            0x9c7,
            0x9e6,
            EE_SCREENS_SETR_REMOVE_FIRST_EFFECT,
            CTL_TRIGGER_EFF_PREV,
            30389,
            IDS_TAB_EFFECT,
        ),
    ] {
        let title = tr(host, noun);
        for row in 0..window.count.saturating_sub(window.first).min(2) {
            let x = 308.0 * row as f32;
            let text = format!("{} {}", title, window.first + row);
            add(header + row, K::Label, x + 45.0, y, 45.0, tr(host, header_text), header_text == IDS_NOT);
            add(label + row, K::Label, x + 103.0, y, 200.0, text.clone(), false);
            if window.count > 1 {
                let offset = (remove + row - EE_SCREENS_SETR_REMOVE_FIRST_CONDITION) as f32;
                add(remove + row, K::Button, 180.0 + 116.0 * offset, 616.0, 115.0, format!("{del} {text}"), true);
            }
        }
        if window.first > 0 {
            add(previous, K::Button, 3.0, y, 20.0, "<".into(), true);
        }
        if window.first < window.count.saturating_sub(2) {
            add(previous + 1, K::Button, 636.0, y, 20.0, ">".into(), true);
        }
    }
}

fn append_trigger_options(
    host: &mut impl EditorTriggersHost,
    options: &TriggerOptions,
    controls: &mut Vec<DetailControl>,
) {
    use DetailControlKind as K;
    let mut add = |id, kind, rect, text, checked| {
        controls.push(DetailControl {
            id,
            kind,
            rect,
            text,
            checked,
            centered: false,
            lines: Vec::new(),
            selected: None,
            thumb: None,
        })
    };
    for (id, label, x, y, checked) in [
        (CTL_TRIGGER_IS_ON, IDS_TRIGGER_IS_ON, 329.0, 510.0, options.on),
        (CTL_TRIGGER_TIMER, IDS_CONDITIONS_TRUE_FOR, 329.0, 535.0, options.timer),
        (CTL_TRIGGER_LOOPING, IDS_LOOPING, 329.0, 586.0, options.looping),
        (CTL_TRIGGER_CINEMATIC, IDS_INCLUDE_IN_CINEMATIC, 583.0, 586.0, options.cinematic),
    ] {
        add(id, K::Check, [x, y, x + 249.0, y + 19.0], tr(host, label), checked);
    }
    if options.timer {
        add(CTL_TRIGGER_DURATION, K::Edit, [349.0, 557.0, 408.0, 576.0], options.duration.to_string(), false);
        add(0x9cb, K::Label, [411.0, 557.0, 510.0, 576.0], tr(host, IDS_SECONDS), false);
    }
}

fn read_trigger_props(
    host: &mut impl EditorTriggersHost,
    options: &TriggerOptions,
    name: &str,
    desc: &str,
) -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: tr(host, IDS_NAME), value: PropertyValue::Text(name.into()) },
        PropertyRow { id: 2, label: tr(host, IDS_DESCRIPTION), value: PropertyValue::Text(desc.into()) },
        PropertyRow { id: 3, label: tr(host, IDS_TRIGGER_IS_ON), value: PropertyValue::Toggle(options.on) },
        PropertyRow { id: 4, label: tr(host, IDS_CONDITIONS_TRUE_FOR), value: PropertyValue::Toggle(options.timer) },
        PropertyRow {
            id: 5,
            label: tr(host, IDS_SECONDS),
            value: PropertyValue::Number { value: options.seconds(), min: 0, max: 3600, step: 5 },
        },
        PropertyRow { id: 6, label: tr(host, IDS_LOOPING), value: PropertyValue::Toggle(options.looping) },
        PropertyRow {
            id: 7,
            label: tr(host, IDS_INCLUDE_IN_CINEMATIC),
            value: PropertyValue::Toggle(options.cinematic),
        },
    ]
}

fn append_clauses(
    rows: &TriggerRows,
    statement: &TriggerStatement,
    operators: &[String; 3],
    controls: &mut Vec<DetailControl>,
) {
    use DetailControlKind as K;
    for (effect, window, slots, names, y) in [
        (false, statement.conditions, &rows.conditions, &rows.condition_names, 664.0),
        (true, statement.effects, &rows.effects, &rows.effect_names, 711.0),
    ] {
        let count = window.count.saturating_sub(window.first).min(2) as usize;
        for (slot, clause) in slots.iter().take(count).enumerate() {
            let x = 308.0 * slot as f32;
            let mut add = |id, kind, left: f32, width: f32, text, checked, lines, selected| {
                controls.push(DetailControl {
                    id,
                    kind,
                    rect: [x + left, y, x + left + width - 1.0, y + 19.0],
                    text,
                    checked,
                    centered: false,
                    lines,
                    selected,
                    thumb: None,
                })
            };
            let (combo, op) = if effect {
                add(
                    CTL_TRIGGER_EFF_DELAY[slot],
                    K::Edit,
                    45.0,
                    45.0,
                    clause.delay.to_string(),
                    false,
                    Vec::new(),
                    None,
                );
                (CTL_TRIGGER_EFF_COMBO[slot], CTL_TRIGGER_EFF_OP[slot])
            } else {
                add(CTL_TRIGGER_COND_NOT[slot], K::Check, 56.0, 22.0, String::new(), clause.negated, Vec::new(), None);
                (CTL_TRIGGER_COND_COMBO[slot], CTL_TRIGGER_COND_OP[slot])
            };
            let target = clause.target as usize;
            add(
                combo,
                K::Combo,
                92.0,
                200.0,
                names.get(target).cloned().unwrap_or_default(),
                false,
                names.to_vec(),
                (target < names.len()).then_some(target),
            );
            let operator = clause.operator.clamp(0, 2) as usize;
            add(
                op,
                K::Combo,
                294.0,
                55.0,
                operators[operator].clone(),
                false,
                operators[1..].to_vec(),
                operator.checked_sub(1),
            );
        }
    }
}

fn read_trigger_conditions(rows: &TriggerRows) -> Vec<TriggerConditionClause> {
    rows.conditions
        .iter()
        .filter_map(|row| {
            Some(TriggerConditionClause {
                negated: row.negated,
                condition_name: rows.condition_names.get(row.target as usize)?.clone(),
                operator: LogicalOp::ALL[row.operator.clamp(0, 2) as usize],
            })
        })
        .collect()
}

fn read_trigger_effects(rows: &TriggerRows) -> Vec<TriggerEffectClause> {
    rows.effects
        .iter()
        .filter_map(|row| {
            Some(TriggerEffectClause {
                delay_secs: row.delay.trim().parse().unwrap_or(0),
                effect_name: rows.effect_names.get(row.target as usize)?.clone(),
                operator: LogicalOp::ALL[row.operator.clamp(0, 2) as usize],
            })
        })
        .collect()
}

/// A provisional view while changing tabs. The selected condition supplies its own
/// controls on the next host refresh, including when it has no editable fields.
fn read_condition_preview(
    host: &mut impl EditorTriggersHost,
    ty: ConditionType,
    draft: &crate::screens::editor_tscreen::TriggerDraft,
) -> Vec<PropertyRow> {
    let player_row = |host: &mut _, id, label, index: usize| PropertyRow {
        id,
        label: tr(host, label),
        value: PropertyValue::Cycle {
            options: player_labels(host, draft.condition_players.list()),
            selected: draft.condition_players.lines[index].unwrap_or(0) as usize,
        },
    };
    let choice_row = |id, label, index: usize| {
        let choice = &draft.choices[index];
        PropertyRow {
            id,
            label,
            value: PropertyValue::Cycle { options: choice.lines.to_vec(), selected: choice.selected.unwrap_or(0) },
        }
    };
    let target_row = |label| PropertyRow {
        id: 1,
        label,
        value: PropertyValue::Cycle {
            options: draft.condition_trigger.lines(),
            selected: draft.condition_trigger.selected.unwrap_or(0),
        },
    };
    match ty {
        ConditionType::AlwaysTrue => Vec::new(),
        ConditionType::Object => vec![
            target_row(tr(host, IDS_TAB_OBJECT)),
            PropertyRow {
                id: 2,
                label: tr(host, IDS_MIN),
                value: PropertyValue::Number { value: draft.number(0) as i32, min: 0, max: 500, step: 1 },
            },
        ],
        ConditionType::PlayerAttribute => vec![
            player_row(host, 1, IDS_SE_PLAYER, 0),
            choice_row(2, tr(host, IDS_ATTRIBUTE), 0),
            choice_row(3, tr(host, IDS_STATE), 1),
            PropertyRow {
                id: 4,
                label: tr(host, IDS_USE_AMOUNT),
                value: PropertyValue::Toggle(!draft.compare_player_attribute),
            },
            PropertyRow {
                id: 5,
                label: tr(host, IDS_AMOUNT),
                value: PropertyValue::Number { value: draft.number(0) as i32, min: 0, max: 100000, step: 50 },
            },
        ],
        ConditionType::PlayerTechnology => {
            vec![player_row(host, 1, IDS_SE_PLAYER, 0), choice_row(2, tr(host, IDS_TECHNOLOGY), 0)]
        }
        ConditionType::TriggerAttribute => vec![
            target_row(tr(host, IDS_TARGET_TRIGGER)),
            PropertyRow { id: 2, label: tr(host, IDS_IS_ON), value: PropertyValue::Toggle(draft.condition_checks[0]) },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_HAS_FIRED),
                value: PropertyValue::Toggle(draft.condition_checks[1]),
            },
        ],
        ConditionType::PlayerDiplomacy => vec![
            player_row(host, 1, IDS_SE_PLAYER, 0),
            player_row(host, 2, IDS_TOWARDS, 1),
            choice_row(3, tr(host, IDS_DIPLOMACY), 0),
        ],
        ConditionType::GameAttribute => {
            let hour = draft.hour.value();
            vec![
                PropertyRow {
                    id: 1,
                    label: tr(host, IDS_DIFFICULTY_LEVEL_AT),
                    value: PropertyValue::Toggle(draft.condition_checks[0]),
                },
                choice_row(2, tr(host, IDS_DIFFICULTY_LEVEL_AT), 0),
                PropertyRow {
                    id: 3,
                    label: tr(host, IDS_ELAPSED_TIME_IS),
                    value: PropertyValue::Toggle(draft.condition_checks[1]),
                },
                PropertyRow {
                    id: 4,
                    label: tr(host, IDS_MIN),
                    value: PropertyValue::Number { value: draft.number(0) as i32, min: 0, max: 36000, step: 15 },
                },
                PropertyRow {
                    id: 5,
                    label: tr(host, IDS_MAX),
                    value: PropertyValue::Number { value: draft.number(1) as i32, min: 0, max: 36000, step: 15 },
                },
                PropertyRow {
                    id: 6,
                    label: tr(host, IDS_HOUR_AT_LEAST),
                    value: PropertyValue::Toggle(draft.condition_checks[2]),
                },
                PropertyRow {
                    id: 7,
                    label: tr(host, IDS_HOUR_AT_LEAST),
                    value: PropertyValue::Number { value: hour.clamp(0, 23), min: 0, max: 23, step: 1 },
                },
            ]
        }
        ConditionType::ChatMessage => {
            vec![PropertyRow {
                id: 1,
                label: tr(host, IDS_GAME_CHAT),
                value: PropertyValue::Text(String::from_utf8_lossy(&draft.chat).into_owned()),
            }]
        }
    }
}

fn read_effect_props(
    host: &mut impl EditorTriggersHost,
    ty: EffectType,
    draft: &crate::screens::editor_tscreen::TriggerDraft,
) -> Vec<PropertyRow> {
    let amount = draft.effect_amount.value();
    let first = draft.effect_checks[0];
    let player = draft.effect_players[0];
    let target_row = |host: &mut _, label, index: usize| {
        let choice = &draft.effect_targets.choices[index];
        PropertyRow {
            id: 1,
            label: tr(host, label),
            value: PropertyValue::Cycle {
                options: choice.lines.iter().map(|v| String::from_utf8_lossy(v).into_owned()).collect(),
                selected: choice.selected.unwrap_or_default() as usize,
            },
        }
    };
    let choice_row = |host: &mut _, label| {
        let choice = &draft.effect_choices[1];
        PropertyRow {
            id: 2,
            label: tr(host, label),
            value: PropertyValue::Cycle {
                options: choice.lines.iter().map(|v| String::from_utf8_lossy(v).into_owned()).collect(),
                selected: choice.selected.unwrap_or_default() as usize,
            },
        }
    };
    let player_row = |host: &mut _| PropertyRow {
        id: 1,
        label: tr(host, IDS_SE_PLAYER),
        value: PropertyValue::Cycle {
            options: player_labels(host, player.list()),
            selected: player.line.unwrap_or_default() as usize,
        },
    };
    match ty {
        EffectType::Object => vec![
            target_row(host, IDS_TAB_OBJECT, 1),
            PropertyRow {
                id: 2,
                label: tr(host, IDS_USE_AREA),
                value: PropertyValue::Toggle(draft.effect_radios[0].checked),
            },
            PropertyRow {
                id: 3,
                label: tr(host, first.label.unwrap_or(IDS_USE_PERCENT)),
                value: PropertyValue::Toggle(first.checked),
            },
            PropertyRow {
                id: 4,
                label: tr(host, IDS_AMOUNT),
                value: PropertyValue::Number { value: amount, min: -10000, max: 10000, step: 25 },
            },
        ],
        EffectType::Player => vec![
            player_row(host),
            choice_row(host, IDS_ATTRIBUTE),
            PropertyRow {
                id: 3,
                label: tr(host, IDS_AMOUNT),
                value: PropertyValue::Number { value: amount, min: -50000, max: 50000, step: 50 },
            },
        ],
        EffectType::Media => vec![
            PropertyRow {
                id: 1,
                label: tr(host, IDS_MESSAGE),
                value: PropertyValue::Text(
                    draft
                        .effect_text
                        .iter()
                        .find(|field| field.visible)
                        .map(|field| String::from_utf8_lossy(&field.text).into_owned())
                        .unwrap_or_default(),
                ),
            },
            PropertyRow {
                id: 2,
                label: tr(host, IDS_CLEAR),
                value: PropertyValue::Toggle(draft.effect_radios[0].checked),
            },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_DURATION_SECS),
                value: PropertyValue::Number { value: amount, min: 0, max: 120, step: 1 },
            },
        ],
        EffectType::Game => vec![
            player_row(host),
            choice_row(host, IDS_WEATHER),
            PropertyRow {
                id: 3,
                label: tr(host, IDS_GAME_SPEED),
                value: PropertyValue::Number { value: amount, min: 0, max: 20, step: 1 },
            },
        ],
        EffectType::Ai => vec![
            player_row(host),
            PropertyRow {
                id: 2,
                label: tr(host, first.label.unwrap_or(IDS_AI_TOGGLE)),
                value: PropertyValue::Toggle(first.checked),
            },
            PropertyRow {
                id: 3,
                label: tr(host, IDS_SET_INT_VALUE_1),
                value: PropertyValue::Number { value: amount, min: 0, max: 100, step: 1 },
            },
        ],
        EffectType::Trigger => {
            vec![target_row(host, IDS_TARGET_TRIGGER, 0), choice_row(host, IDS_STATE)]
        }
    }
}

fn read_object_props(host: &mut impl EditorTriggersHost, fields: &ObjectFields, initialized: bool) -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: tr(host, IDS_OWNER),
            value: PropertyValue::Cycle {
                options: if initialized { object_players(host, fields, ObjectPlayer::Owner) } else { Vec::new() },
                selected: fields.player_lines[ObjectPlayer::Owner as usize].unwrap_or_default() as usize,
            },
        },
        PropertyRow {
            id: 3,
            label: tr(host, IDS_MIN),
            value: PropertyValue::Number {
                value: fields.counts.min.parse().unwrap_or_default(),
                min: 0,
                max: 500,
                step: 1,
            },
        },
        PropertyRow {
            id: 4,
            label: tr(host, IDS_TAB_AREA),
            value: PropertyValue::Toggle(fields.filters[ObjectFilter::Area as usize] != FilterState::Off),
        },
        PropertyRow {
            id: 5,
            label: tr(host, IDS_ATTRIBUTE),
            value: PropertyValue::Toggle(fields.filters[ObjectFilter::Attribute as usize] != FilterState::Off),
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
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Minimap(scenario_editor::EditorMinimapInput),
    EditClause(ClauseEdit),
    JumpToEntry(u32, u32),
    Statement(StatementAction),
    SetTriggerFlag(TriggerFlag, bool),
    SetTriggerDuration(String),
    ChooseEntry(u32),
    ShowTab(TriggerSubScreen),
    SetObjectMode(ObjectMode),
    SelectObjectUnit(u32),
    SelectTriggerType(TypeChoice),
    SetObjectNumber(ObjectNumber, String),
    SetConditionChat(String),
    SetConditionNumber(usize, String),
    SetEffectText(EffectText, String),
    SetEffectAmount(String),
    SetEffectCheck(usize, bool),
    CompareConditionPlayer(bool),
    SetConditionCheck(usize, bool),
    SetConditionTrigger(usize),
    SetEffectChoice(usize, usize),
    SetEffectPlayer(TriggerPlayer, u32),
    SetConditionPlayer(TriggerPlayer, u32),
    SetConditionChoice(usize, usize),
    SetObjectFlag(ObjectFlag, bool),
    SetObjectChoice(ObjectChoice, u32),
    SetObjectPlayer(ObjectPlayer, u32),
    SetObjectReference(ObjectReference, u32),
    CycleObjectFilter(ObjectFilter),
    CommitObjectCounts,
    SetAreaMode(AreaMode),
    ScenarioEvent(u32),
    ChooseEffectRadio(usize),
    SetObjectCategory(ObjectCategory, usize),
    SetEffectTarget(usize, usize),
    TriggerControl(u32),
    SetTriggerName(String),
    SetTriggerDescription(String),
    MoveMilitaryObject {
        side: usize,
        line: usize,
    },
    /// Drag the condition or effect slider thumb to the design point.
    SliderDragTo {
        control: u32,
        x: i32,
        y: i32,
    },
    /// Page toward the design point where the track click ended.
    SliderReleaseAt {
        control: u32,
        x: i32,
        y: i32,
    },
    /// The toolkit form's mouse location set to the design point (`UIForm::UpdateMouseLocation`).
    PointerAt {
        x: i32,
        y: i32,
    },
}

/// Messages produced by the Trigger / Condition / Effect / Action sub-dialog widgets.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    RevealTextRow {
        control: u32,
        row: usize,
        visible: usize,
    },
    Minimap(scenario_editor::EditorMinimapInput),
    JumpToEntry(u32, u32),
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
    CommitObjectCounts,
    SelectMapUnit(usize),
    // Area sub-dialog
    SetAreaMode(AreaMode),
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
    CommitConditionChat,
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
    /// The pointer moved to the design point (`x`, `y`): the toolkit form's mouse location, for its controls'
    /// mouse-over and its help label (`UIForm::UpdateMouseLocation`).
    PointerMoved {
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
    /// The message and dialogue boxes are mutually exclusive.
    effect_top: usize,
    description_top: usize,
    /// Fonts for the help label and effect text boxes.
    fonts: super::toolkit_text::FontCache,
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
            effect_top: 0,
            description_top: 0,
            fonts: super::toolkit_text::FontCache::default(),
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
        if self.snapshot.selected_entry != snapshot.selected_entry
            || self.snapshot.selected_action != snapshot.selected_action
            || self.snapshot.active_sub != snapshot.active_sub
        {
            self.effect_top = 0;
            self.description_top = 0;
        }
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
        self.snapshot.built_in_entry = snapshot.built_in_entry;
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
        self.snapshot.condition_preview = snapshot.condition_preview;
        self.snapshot.effect_type = snapshot.effect_type;
        self.snapshot.action_palette = snapshot.action_palette;
        self.snapshot.selected_action = snapshot.selected_action;
        self.snapshot.effect_props = snapshot.effect_props;
        self.snapshot.effect_target_pages = snapshot.effect_target_pages;
        self.snapshot.object_select_on_map = snapshot.object_select_on_map;
        self.snapshot.object_props = snapshot.object_props;
        self.snapshot.selected_map_units = snapshot.selected_map_units;
        self.snapshot.area_mode = snapshot.area_mode;
        self.snapshot.area_props = snapshot.area_props;
        self.snapshot.status_text = snapshot.status_text;
        self.snapshot.help_popup = snapshot.help_popup;
        self.snapshot.minimap.refresh(snapshot.minimap);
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
            Message::JumpToEntry(page, target) => vec![Action::JumpToEntry(page, target)],
            Message::SelectSubScreen(sub) => {
                if sub == TriggerSubScreen::Conditions && self.snapshot.active_sub != sub {
                    self.snapshot.detail_controls.clear();
                }
                self.snapshot.active_sub = sub;
                self.open_combo = None;
                vec![Action::ShowTab(sub)]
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
                vec![Action::ChooseEntry(line)]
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
                self.snapshot
                    .trigger_conditions
                    .get(idx)
                    .map_or_else(Vec::new, |c| vec![Action::EditClause(ClauseEdit::Negate(slot, c.negated))])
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
                self.snapshot.trigger_conditions.get(idx).map_or_else(Vec::new, |clause| {
                    vec![Action::EditClause(ClauseEdit::Operator(control, clause.operator.index() as i32))]
                })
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
                vec![Action::Statement(StatementAction::Remove(control))]
            }
            Message::StepConditions(delta) => {
                let max = self.snapshot.trigger_conditions.len().saturating_sub(1);
                self.snapshot.first_condition =
                    (self.snapshot.first_condition as isize + delta).clamp(0, max as isize) as usize;
                let control = if delta < 0 { CTL_TRIGGER_COND_PREV } else { CTL_TRIGGER_COND_NEXT };
                vec![Action::Statement(StatementAction::Step(control - CTL_TRIGGER_COND_PREV))]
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
                self.snapshot.trigger_effects.get(idx).map_or_else(Vec::new, |clause| {
                    vec![Action::EditClause(ClauseEdit::Operator(control, clause.operator.index() as i32))]
                })
            }
            Message::RemoveEffectClause(slot) => {
                let idx = self.snapshot.first_effect + slot;
                if idx < self.snapshot.trigger_effects.len() {
                    self.snapshot.trigger_effects.remove(idx);
                }
                let control =
                    if slot == 0 { EE_SCREENS_SETR_REMOVE_FIRST_EFFECT } else { EE_SCREENS_SETR_REMOVE_SECOND_EFFECT };
                vec![Action::Statement(StatementAction::Remove(control))]
            }
            Message::StepEffects(delta) => {
                let max = self.snapshot.trigger_effects.len().saturating_sub(1);
                self.snapshot.first_effect =
                    (self.snapshot.first_effect as isize + delta).clamp(0, max as isize) as usize;
                let control = if delta < 0 { CTL_TRIGGER_EFF_PREV } else { CTL_TRIGGER_EFF_NEXT };
                vec![Action::Statement(StatementAction::Step(control - CTL_TRIGGER_COND_PREV))]
            }
            Message::SelectConditionType(ty) => {
                self.snapshot.condition_type = ty;
                self.open_combo = None;
                vec![Action::SelectTriggerType(TypeChoice::Condition(ty.combo_index() + 2))]
            }
            Message::SelectEffectType(ty) => {
                self.snapshot.effect_type = ty;
                self.open_combo = None;
                self.action_category = Some(self.snapshot.effect_type_labels[ty.combo_index() as usize].clone());
                vec![Action::SelectTriggerType(TypeChoice::Effect(ty.combo_index() + 1))]
            }
            Message::SelectAction(id) => {
                self.snapshot.selected_action = Some(id);
                if let Some(item) = self.snapshot.action_palette.iter().find(|a| a.id == id) {
                    self.snapshot.status_text = item.label.clone();
                }
                vec![Action::SetEffectChoice(0, id as usize)]
            }
            Message::ActionCategory(cat) => {
                self.action_category = cat;
                Vec::new()
            }
            Message::ActionFilter(q) => {
                self.action_filter = q;
                Vec::new()
            }
            Message::CommitConditionChat => vec![Action::ScenarioEvent(EE_SCREENS_SE_SELECT_NAME)],
            Message::CommitObjectCounts => vec![Action::CommitObjectCounts],
            Message::SetObjectSelectOnMap(on_map) => {
                self.snapshot.object_select_on_map = on_map;
                for control in &mut self.snapshot.detail_controls {
                    match control.id {
                        CTL_OBJECT_UNITS_RADIO => control.checked = on_map,
                        CTL_OBJECT_SPEC_RADIO => control.checked = !on_map,
                        _ => {}
                    }
                }
                vec![Action::SetObjectMode(if on_map { ObjectMode::Map } else { ObjectMode::Specification })]
            }
            Message::SelectMapUnit(idx) => {
                if idx < self.snapshot.selected_map_units.len() {
                    vec![Action::SelectObjectUnit(idx as u32)]
                } else {
                    vec![]
                }
            }
            Message::SetAreaMode(mode) => {
                self.snapshot.area_mode = mode;
                self.open_combo = None;
                vec![Action::SetAreaMode(mode)]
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
                if (CTL_EFFECT_ACTION_COMBO..=CTL_EFFECT_CHOICE + 1).contains(&control) {
                    return vec![Action::SetEffectChoice((control - CTL_EFFECT_ACTION_COMBO) as usize, line)];
                }
                if (CTL_EFFECT_PLAYER_COMBO..=CTL_EFFECT_PLAYER_COMBO + 1).contains(&control) {
                    let role =
                        if control == CTL_EFFECT_PLAYER_COMBO { TriggerPlayer::Primary } else { TriggerPlayer::Other };
                    return vec![Action::SetEffectPlayer(role, line as u32)];
                }
                if matches!(control, CTL_CONDITION_PLAYER_COMBO | CTL_CONDITION_PLAYER2_COMBO) {
                    return vec![Action::SetConditionPlayer(
                        if control == CTL_CONDITION_PLAYER_COMBO {
                            TriggerPlayer::Primary
                        } else {
                            TriggerPlayer::Other
                        },
                        line as u32,
                    )];
                }
                if (CTL_CONDITION_COMBO_0..=CTL_CONDITION_COMBO_2).contains(&control) {
                    return vec![Action::SetConditionChoice((control - CTL_CONDITION_COMBO_0) as usize, line)];
                }
                if control == CTL_CONDITION_SCEN_COMBO {
                    return vec![Action::SetConditionTrigger(line)];
                }
                if self.snapshot.active_sub == TriggerSubScreen::Objects {
                    if let Some(reference) = ObjectReference::from_id(control) {
                        return vec![Action::SetObjectReference(reference, line as u32)];
                    }
                    if let Some(role) = ObjectPlayer::from_id(control) {
                        return vec![Action::SetObjectPlayer(role, line as u32)];
                    }
                    if let Some(choice) = ObjectChoice::from_id(control) {
                        return vec![Action::SetObjectChoice(choice, line as u32)];
                    }
                    return match control {
                        CTL_OBJECT_FAMILY => vec![Action::SetObjectCategory(ObjectCategory::Family, line)],
                        CTL_OBJECT_CLASS => vec![Action::SetObjectCategory(ObjectCategory::Class, line)],
                        _ => Vec::new(),
                    };
                }
                if matches!(control, 0x9ce..=0x9d1 | 0x9d4..=0x9d7) {
                    return vec![Action::EditClause(ClauseEdit::Select(control, line as u32))];
                }
                if (CTL_EFFECT_SCEN_COMBO..=CTL_EFFECT_SCEN_COMBO + 3).contains(&control) {
                    return vec![Action::SetEffectTarget((control - CTL_EFFECT_SCEN_COMBO) as usize, line)];
                }
                Vec::new()
            }
            Message::ClickDetailControl(control) => {
                self.open_combo = None;
                if (CTL_EFFECT_AREA_RADIO..=CTL_EFFECT_AREA_RADIO + 5).contains(&control) {
                    let index = control - CTL_EFFECT_AREA_RADIO;
                    let pair = CTL_EFFECT_AREA_RADIO + (index ^ 1);
                    let fields = &mut self.snapshot.detail_controls;
                    if !fields.iter().any(|f| f.id == control && !f.checked) {
                        return Vec::new();
                    }
                    for field in fields.iter_mut().filter(|f| f.id == control || f.id == pair) {
                        field.checked = field.id == control;
                    }
                    return vec![Action::ChooseEffectRadio(index as usize)];
                }
                if (CTL_EFFECT_CHECK_0..=CTL_EFFECT_CHECK_0 + 1).contains(&control) {
                    if let Some(c) = self.snapshot.detail_controls.iter_mut().find(|c| c.id == control) {
                        c.checked = !c.checked;
                        return vec![Action::SetEffectCheck((control - CTL_EFFECT_CHECK_0) as usize, c.checked)];
                    }
                    return Vec::new();
                }
                if (CTL_CONDITION_CHECK_0..=CTL_CONDITION_CHECK_2).contains(&control) {
                    if let Some(c) = self.snapshot.detail_controls.iter_mut().find(|c| c.id == control) {
                        c.checked = !c.checked;
                        return vec![Action::SetConditionCheck((control - CTL_CONDITION_CHECK_0) as usize, c.checked)];
                    }
                    return Vec::new();
                }
                if matches!(control, CTL_CONDITION_USE_AMOUNT | CTL_CONDITION_USE_ATTR) {
                    return vec![Action::CompareConditionPlayer(control == CTL_CONDITION_USE_ATTR)];
                }
                if let Some(filter) = ObjectFilter::from_id(control) {
                    if let Some(c) = self.snapshot.detail_controls.iter_mut().find(|c| c.id == control) {
                        if let DetailControlKind::Filter(state) = &mut c.kind {
                            *state = state.next();
                            c.checked = *state != FilterState::Off;
                            return vec![Action::CycleObjectFilter(filter)];
                        }
                    }
                    return Vec::new();
                }
                if matches!(control, 0x844 | 0x857) {
                    if let Some(c) = self.snapshot.detail_controls.iter_mut().find(|c| c.id == control) {
                        c.checked = !c.checked;
                        let flag = if control == 0x844 { ObjectFlag::Dynamic } else { ObjectFlag::Percent };
                        return vec![Action::SetObjectFlag(flag, c.checked)];
                    }
                    return Vec::new();
                }
                if matches!(control, CTL_OBJECT_UNITS_RADIO | CTL_OBJECT_SPEC_RADIO) {
                    return self.update(Message::SetObjectSelectOnMap(control == CTL_OBJECT_UNITS_RADIO));
                }
                if let Some(slot) = CTL_TRIGGER_COND_NOT.iter().position(|&id| id == control) {
                    if let Some(dc) = self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) {
                        dc.checked = !dc.checked;
                        return vec![Action::EditClause(ClauseEdit::Negate(slot, dc.checked))];
                    }
                    return Vec::new();
                }
                if let Some(action) = StatementAction::from_control(control) {
                    return vec![Action::Statement(action)];
                }
                let flag = match control {
                    CTL_TRIGGER_IS_ON => TriggerFlag::On,
                    CTL_TRIGGER_TIMER => TriggerFlag::Timer,
                    CTL_TRIGGER_LOOPING => TriggerFlag::Looping,
                    CTL_TRIGGER_CINEMATIC => TriggerFlag::Cinematic,
                    _ => return vec![Action::TriggerControl(control)],
                };
                let Some(dc) = self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) else {
                    return Vec::new();
                };
                dc.checked = !dc.checked;
                vec![Action::SetTriggerFlag(flag, dc.checked)]
            }
            Message::RevealTextRow { control, row, visible } => {
                let top = if control == CTL_TEXT_EDIT { &mut self.description_top } else { &mut self.effect_top };
                *top = (*top).clamp((row + 1).saturating_sub(visible.max(1)), row);
                Vec::new()
            }
            Message::EditText { control, text } => match control {
                CTL_NAME_EDIT => {
                    self.snapshot.entry_name = text.clone();
                    vec![Action::SetTriggerName(text)]
                }
                CTL_TEXT_EDIT => {
                    self.snapshot.entry_description = text.clone();
                    vec![Action::SetTriggerDescription(text)]
                }
                _ => match self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) {
                    Some(dc) if dc.kind == DetailControlKind::Edit => {
                        if let Some(field) = EffectText::from_id(control) {
                            dc.text = field.edit(&text).to_owned();
                            return vec![Action::SetEffectText(field, dc.text.clone())];
                        }
                        if control == CTL_EFFECT_NUM_EDIT {
                            dc.text = crate::screens::editor_tscreen::TriggerDraft::number_text(&text);
                            return vec![Action::SetEffectAmount(dc.text.clone())];
                        }
                        if matches!(control, CTL_CONDITION_NUM_EDIT | CTL_CONDITION_NUM_EDIT_1) {
                            let index = (control - CTL_CONDITION_NUM_EDIT) as usize;
                            dc.text = crate::screens::editor_tscreen::TriggerDraft::number_text(&text);
                            return vec![Action::SetConditionNumber(index, dc.text.clone())];
                        }
                        if control == CTL_CONDITION_CHAT_EDIT {
                            let line = crate::screens::editor_tscreen::TriggerDraft::chat_line(text.as_bytes());
                            dc.text = String::from_utf8_lossy(line).into_owned();
                            return vec![Action::SetConditionChat(dc.text.clone())];
                        }
                        if let Some(field) = object_number(control) {
                            dc.text = crate::screens::editor_object::numeric_edit(&text).to_string();
                            return vec![Action::SetObjectNumber(field, dc.text.clone())];
                        }
                        if let Some(slot) = CTL_TRIGGER_EFF_DELAY.iter().position(|&id| id == control) {
                            dc.text = text.clone();
                            return vec![Action::EditClause(ClauseEdit::Delay(slot, text))];
                        }
                        if control == CTL_TRIGGER_DURATION {
                            dc.text = text.clone();
                            return vec![Action::SetTriggerDuration(text)];
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                },
            },
            Message::Toolbar(act) => match scenario_editor::toolbar_call(act) {
                scenario_editor::ToolbarCall::Event(ev) => vec![Action::ScenarioEvent(ev)],
                scenario_editor::ToolbarCall::Control(c) => vec![Action::TriggerControl(c)],
            },
            Message::SelectDetailListLine { control, line } => {
                self.open_combo = None;
                match self.snapshot.detail_controls.iter_mut().find(|d| d.id == control) {
                    Some(dc) if dc.kind == DetailControlKind::List && line < dc.lines.len() => {
                        dc.selected = Some(line);
                        if control == CTL_OBJECT_UNIT_LIST {
                            vec![Action::SelectObjectUnit(line as u32)]
                        } else {
                            use crate::screens::editor_tscreen::military::{FIRST, RECTS};
                            let Some(side) = control.checked_sub(FIRST).filter(|&id| id < RECTS.len() as u32) else {
                                return Vec::new();
                            };
                            vec![Action::MoveMilitaryObject { side: side as usize, line }]
                        }
                    }
                    _ => Vec::new(),
                }
            }
            Message::SliderDrag { control, x, y } => {
                self.open_combo = None;
                vec![Action::SliderDragTo { control, x, y }]
            }
            Message::Minimap(input) => vec![Action::Minimap(input)],
            Message::PointerMoved { x, y } => vec![Action::PointerAt { x, y }],
            Message::SliderRelease { control, x, y } => {
                self.open_combo = None;
                vec![Action::SliderReleaseAt { control, x, y }]
            }
        }
    }

    fn apply_property_change(&mut self, change: PropertyChange) -> Vec<Action> {
        let rows = match self.snapshot.active_sub {
            TriggerSubScreen::Triggers => &mut self.snapshot.trigger_props,
            TriggerSubScreen::Conditions => return Vec::new(),
            TriggerSubScreen::Effects => &mut self.snapshot.effect_props,
            TriggerSubScreen::Objects => &mut self.snapshot.object_props,
            TriggerSubScreen::Areas => &mut self.snapshot.area_props,
        };
        apply_row_change(rows, &change);

        match (self.snapshot.active_sub, &change) {
            (TriggerSubScreen::Triggers, PropertyChange::Text(1, text)) => {
                self.snapshot.entry_name = text.clone();
                vec![Action::SetTriggerName(text.clone())]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Text(2, text)) => {
                self.snapshot.entry_description = text.clone();
                vec![Action::SetTriggerDescription(text.clone())]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Toggle(id, value)) => {
                let flag = match id {
                    3 => TriggerFlag::On,
                    4 => TriggerFlag::Timer,
                    6 => TriggerFlag::Looping,
                    7 => TriggerFlag::Cinematic,
                    _ => return Vec::new(),
                };
                vec![Action::SetTriggerFlag(flag, *value)]
            }
            (TriggerSubScreen::Triggers, PropertyChange::Number(5, value)) => {
                vec![Action::SetTriggerDuration(value.to_string())]
            }
            (TriggerSubScreen::Effects, PropertyChange::Cycle(1, line))
                if matches!(self.snapshot.effect_type, EffectType::Player | EffectType::Ai | EffectType::Game) =>
            {
                vec![Action::SetEffectPlayer(TriggerPlayer::Primary, *line as u32)]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(id, value))
                if matches!((self.snapshot.effect_type, *id), (EffectType::Object, 3) | (EffectType::Ai, 2)) =>
            {
                vec![Action::SetEffectCheck(0, *value)]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(2, use_area))
                if self.snapshot.effect_type == EffectType::Object =>
            {
                vec![Action::ChooseEffectRadio(usize::from(!*use_area))]
            }
            (TriggerSubScreen::Effects, PropertyChange::Toggle(2, clear))
                if self.snapshot.effect_type == EffectType::Media =>
            {
                vec![Action::ChooseEffectRadio(usize::from(!*clear))]
            }
            (TriggerSubScreen::Objects, PropertyChange::Toggle(4, _)) => {
                vec![Action::CycleObjectFilter(ObjectFilter::Area)]
            }
            (TriggerSubScreen::Objects, PropertyChange::Toggle(5, _)) => {
                vec![Action::CycleObjectFilter(ObjectFilter::Attribute)]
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
            hidden_layers.push(scenario_editor::view_editor_minimap::<Message, R>(
                size,
                self.active_minimap(),
                self.snapshot.minimap.flare.clone(),
                Message::Minimap,
            ));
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

        // Side buttons right of the entry list start at y=480 with a 20-pixel pitch.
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
            // 6a. `Name` label (329, 458, 250x16) + `Name` edit box (329, 480, 250x17)
            if !self.snapshot.built_in_entry {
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
                        self.description_input(|visible| make_edit(visible, true)).unwrap_or_else(|| {
                            editor_subscreens::typing_layer(
                                make_edit(self.snapshot.entry_description.clone(), true),
                                self.snapshot.entry_description.as_str(),
                                text_sz,
                                98.0 * sy,
                                |text| Message::EditText { control: CTL_TEXT_EDIT, text },
                                None,
                            )
                        }),
                    )
                    .into(),
                ));
            }

            // 6c. Sub-screen upper-middle controls (`x = 329, y = 504..600`)
            match self.snapshot.active_sub {
                TriggerSubScreen::Conditions if !self.snapshot.built_in_entry => {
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
                TriggerSubScreen::Effects if !self.snapshot.built_in_entry => {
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
                    let mode_idx = self.snapshot.area_mode as usize;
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
        layers.push(scenario_editor::view_editor_minimap::<Message, R>(
            size,
            self.active_minimap(),
            self.snapshot.minimap.flare.clone(),
            Message::Minimap,
        ));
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

        // 10. The form's help label over everything (the toolkit's tool tip)
        if let Some(help) = &self.snapshot.help_popup {
            layers.push(help.view::<Message, R>(&self.fonts, (sx, sy)));
        }

        editor_subscreens::pointer_layer(
            Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into(),
            (sx, sy),
            |x, y| Message::PointerMoved { x, y },
        )
    }

    /// Keep the description's text styling and wrap against its own viewport.
    /// The entry description and the selected media action may both be visible.
    fn description_input<'a, R: UiRenderer + 'static>(
        &'a self,
        render: impl FnOnce(String) -> Element<'a, Message, R>,
    ) -> Option<Element<'a, Message, R>> {
        use super::toolkit_text::Face;
        use ee_base::plat_ui::{
            rect::UiRect,
            text_box::{self, TextBoxGeometry},
        };
        let value = &self.snapshot.entry_description;
        let font = self.fonts.get(Face::Sans, 11, false)?;
        // The visible text area is 200px wide. The original frame reserves
        // another 20px on its right for the scrollbar.
        let geometry = TextBoxGeometry { rect: UiRect::new(589.0, 478.0, 808.0, 575.0), border: 4, font_height: 14 };
        let view = text_box::view(&geometry, value.as_bytes(), self.description_top as u32, &mut |bytes| {
            font.measure(&String::from_utf8_lossy(bytes)) as f32
        });
        let top = view.top as usize;
        let end = (top + view.visible as usize).min(view.lines.len());
        let visible = String::from_utf8_lossy(&view.lines[top..end].join(&b'\n')).into_owned();
        let input = Element::new(super::editor_multiline::Input {
            control: CTL_TEXT_EDIT,
            value,
            geometry,
            font,
            top,
            size: Size::new(200.0, 98.0),
            edit: |control, text| Message::EditText { control, text },
            reveal: |control, row, visible| Message::RevealTextRow { control, row, visible },
            lookup: None,
        });
        Some(Stack::with_children(vec![render(visible), input]).width(Length::Fill).height(Length::Fill).into())
    }

    fn media_input<'a, R: UiRenderer + 'static>(
        &'a self,
        dc: &'a DetailControl,
        rect: Rectangle,
    ) -> Option<Element<'a, Message, R>> {
        use super::toolkit_text::ControlFont;
        use crate::gamecpp::startup::FONT_U531930;
        use ee_base::plat_ui::{
            rect::UiRect,
            text_box::{self, TextBoxGeometry},
        };
        let [x, y, right, bottom] = dc.rect;
        let size = Size::new(right - x, bottom - y);
        let font = self.fonts.control(
            ControlFont::global(FONT_U531930),
            Rectangle::with_size(size),
            2.0,
            DESIGN.height,
            DESIGN.height,
        )?;
        let geometry =
            TextBoxGeometry { rect: UiRect::new(x, y, right, bottom), border: 2, font_height: font.line_height() };
        let view = text_box::view(&geometry, dc.text.as_bytes(), self.effect_top as u32, &mut |bytes| {
            font.measure(&String::from_utf8_lossy(bytes)) as f32
        });
        let top = view.top as usize;
        let mut glyphs = Vec::new();
        let sx = rect.width / size.width;
        let sy = rect.height / size.height;
        let scaled =
            self.fonts.control(ControlFont::global(FONT_U531930), rect, 2.0, DESIGN.height * sy, DESIGN.height)?;
        for (row, line) in view.lines.iter().skip(top).take(view.visible as usize).enumerate() {
            let baseline = 3.0 + font.ascent() as f32 + row as f32 * font.line_height() as f32;
            scaled.place(&String::from_utf8_lossy(line), 3.0 * sx - 2.0, baseline * sy - 2.0, &mut glyphs);
        }
        let shown =
            container(scaled.text(glyphs, Color::from_rgb8(255, 248, 32)).width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.40))),
                    ..Default::default()
                });
        let input = Element::new(super::editor_multiline::Input {
            control: dc.id,
            value: &dc.text,
            geometry,
            font,
            top,
            size,
            edit: |control, text| Message::EditText { control, text },
            reveal: |control, row, visible| Message::RevealTextRow { control, row, visible },
            lookup: None,
        });
        let shown = theme::bevel_frame(shown.into(), 2.0, true);
        let stack: Element<'_, Message, R> =
            Stack::with_children(vec![shown, input]).width(Length::Fill).height(Length::Fill).into();
        Some(stack)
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
                DetailControlKind::Label | DetailControlKind::RedLabel | DetailControlKind::RightLabel => {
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
                        if dc.kind == DetailControlKind::RightLabel {
                            c = c.align_x(alignment::Horizontal::Right);
                        }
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
                    let multiline =
                        matches!(EffectText::from_id(control), Some(EffectText::Message | EffectText::Dialogue));
                    let edit = multiline.then(|| self.media_input(dc, rect)).flatten().unwrap_or_else(|| {
                        editor_subscreens::typing_layer(
                            theme::bevel_frame(c.into(), 2.0, true),
                            dc.text.as_str(),
                            text_sz,
                            h * sy,
                            move |text| Message::EditText { control, text },
                            match control {
                                CTL_OBJECT_MIN_EDIT | 0x838 => Some(Message::CommitObjectCounts),
                                CTL_CONDITION_CHAT_EDIT => Some(Message::CommitConditionChat),
                                _ => None,
                            },
                        )
                    });
                    let key = match control {
                        0x97e => Some("et_effect_message"),
                        0x97f => Some("et_effect_dialogue"),
                        0x983 => Some("et_effect_text"),
                        CTL_CONDITION_CHAT_EDIT => Some("et_condition_chat_edit"),
                        CTL_CONDITION_NUM_EDIT => Some("et_condition_number"),
                        CTL_CONDITION_NUM_EDIT_1 => Some("et_condition_max"),
                        _ => None,
                    };
                    if let Some(key) = key {
                        ProbeWrap::new(key, dc.text.as_str(), edit).into()
                    } else {
                        edit
                    }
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
                    let combo = button(inner)
                        .padding(0)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_, _| button::Style {
                            background: None,
                            border: Border::default(),
                            ..button::Style::default()
                        })
                        .on_press(Message::ToggleCombo(dc.id));
                    let page = match dc.id {
                        CTL_CONDITION_SCEN_COMBO => Some(0),
                        id if (CTL_EFFECT_SCEN_COMBO..=CTL_EFFECT_SCEN_COMBO + 3).contains(&id) => {
                            Some(self.snapshot.effect_target_pages[(id - CTL_EFFECT_SCEN_COMBO) as usize])
                        }
                        0x9ce | 0x9cf => Some(1),
                        0x9d4 | 0x9d5 => Some(2),
                        0x847 => Some(4),
                        _ => None,
                    };
                    let combo: Element<'_, Message, R> = if dc.id == CTL_CONDITION_PLAYER_COMBO {
                        ProbeWrap::new("et_condition_player", dc.text.as_str(), combo).into()
                    } else if dc.id == CTL_CONDITION_PLAYER2_COMBO {
                        ProbeWrap::new("et_condition_player2", dc.text.as_str(), combo).into()
                    } else if dc.id == CTL_CONDITION_COMBO_0 {
                        ProbeWrap::new("et_condition_choice", dc.text.as_str(), combo).into()
                    } else if dc.id == CTL_CONDITION_COMBO_1 {
                        ProbeWrap::new("et_condition_operator", dc.text.as_str(), combo).into()
                    } else if dc.id == CTL_CONDITION_SCEN_COMBO {
                        ProbeWrap::new("et_condition_target", dc.text.as_str(), combo).into()
                    } else if let Some(key) = object_combo_key(dc.id) {
                        ProbeWrap::new(key, dc.text.as_str(), combo).into()
                    } else {
                        combo.into()
                    };
                    if let Some((kind, target)) = page.zip(dc.selected) {
                        iced_widget::mouse_area(combo).on_right_press(Message::JumpToEntry(kind, target as u32)).into()
                    } else {
                        combo
                    }
                }
                DetailControlKind::Radio | DetailControlKind::Check | DetailControlKind::Filter(_) => {
                    let icon = match (dc.kind, dc.checked) {
                        (DetailControlKind::Filter(FilterState::Negated), _) => &self.assets.chrome.controls.check_not,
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
                    let key = match dc.id {
                        0x846 => Some("et_obj_area"),
                        0x848 => Some("et_obj_near"),
                        0x84a => Some("et_obj_attribute"),
                        0x84e => Some("et_obj_visible"),
                        0x850 => Some("et_obj_state"),
                        0x852 => Some("et_obj_selected"),
                        CTL_CONDITION_CHECK_0 => Some("et_condition_difficulty_or_on"),
                        CTL_CONDITION_CHECK_1 => Some("et_condition_elapsed_or_fired"),
                        CTL_CONDITION_CHECK_2 => Some("et_condition_hour"),
                        CTL_CONDITION_USE_AMOUNT => Some("et_condition_amount"),
                        CTL_CONDITION_USE_ATTR => Some("et_condition_attribute"),
                        CTL_OBJECT_UNITS_RADIO => Some("et_obj_mode_map"),
                        CTL_OBJECT_SPEC_RADIO => Some("et_obj_mode_spec"),
                        CTL_TRIGGER_IS_ON => Some("et_trigger_on"),
                        CTL_TRIGGER_TIMER => Some("et_trigger_timer"),
                        CTL_TRIGGER_LOOPING => Some("et_trigger_looping"),
                        CTL_TRIGGER_CINEMATIC => Some("et_trigger_cinematic"),
                        _ => None,
                    };
                    if let Some(key) = key {
                        ProbeWrap::new(key, dc.text.as_str(), btn).into()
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
                    // The thumb bounds distinguish dragging from paging along the track.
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
                            let button = button(row)
                                .padding(0)
                                .width(Length::Fill)
                                .style(|_, _| button::Style { background: None, ..button::Style::default() })
                                .on_press(Message::SelectDetailListLine { control: dc.id, line: i });
                            use crate::screens::editor_tscreen::military::FIRST;
                            let key = match dc.id {
                                CTL_OBJECT_UNIT_LIST => "et_obj_unit",
                                FIRST => "et_military_available",
                                id if id == FIRST + 1 => "et_military_added",
                                _ => return button.into(),
                            };
                            ProbeWrap::new(key, line.as_str(), button).into()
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
            let items = AreaMode::ALL
                .into_iter()
                .map(|mode| {
                    (
                        self.snapshot.area_mode_labels[mode as usize].clone(),
                        self.snapshot.area_mode == mode,
                        Message::SetAreaMode(mode),
                    )
                })
                .collect();
            ([329.0, 524.0, 250.0, 60.0], items)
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
                let area_mode = if let Message::SetAreaMode(mode) = &msg { Some(*mode) } else { None };
                let type_key = match &msg {
                    Message::SelectConditionType(ty) => Some(ty.probe_key()),
                    Message::SelectEffectType(ty) => Some(ty.probe_key()),
                    _ => None,
                };
                let row_button = button(row_el)
                    .padding(0)
                    .width(Length::Fill)
                    .style(|_, _| button::Style {
                        background: None,
                        border: Border::default(),
                        ..button::Style::default()
                    })
                    .on_press(msg);
                if let Some(mode) = area_mode {
                    let key = match mode {
                        AreaMode::Rectangle => "et_area_rect",
                        AreaMode::ContinentTile => "et_area_continent",
                        AreaMode::TownTile => "et_area_town",
                    };
                    ProbeWrap::new(key, self.snapshot.area_mode_labels[mode as usize].as_str(), row_button).into()
                } else if let Some(key) = type_key {
                    ProbeWrap::new(key, "", row_button).into()
                } else if matches!(open_id, CTL_CONDITION_PLAYER_COMBO | CTL_CONDITION_PLAYER2_COMBO) {
                    ProbeWrap::new("et_condition_player_option", "", row_button).into()
                } else if (CTL_CONDITION_COMBO_0..=CTL_CONDITION_COMBO_2).contains(&open_id) {
                    ProbeWrap::new("et_condition_option", "", row_button).into()
                } else if open_id == CTL_CONDITION_SCEN_COMBO {
                    ProbeWrap::new("et_condition_target_choice", "", row_button).into()
                } else if object_combo_key(open_id).is_some() {
                    ProbeWrap::new("et_obj_choice", "", row_button).into()
                } else {
                    row_button.into()
                }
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
            TriggerSubScreen::Conditions => {
                let Some(preview) = self.snapshot.condition_preview.as_deref() else { return };
                self.view_condition_preview::<R>(preview, sy, skin)
            }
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

    fn view_condition_preview<'a, R: UiRenderer + 'static>(
        &'a self,
        preview: &'a [PropertyRow],
        sy: f32,
        skin: &EditorWidgetSkin,
    ) -> Element<'a, Message, R> {
        let props = PropertyGrid::new(skin.clone(), "et_condition_preview", preview, Message::PropertyChanged)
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
