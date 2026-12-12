//! The scenario editor's main form whole in Rust (`EEUIFScenarioEditor`, once `Scenario Editor/EEUIFScenarioEditor.cpp`
//! 0x19cc39..0x1a0315): its constructor (the edge scroll, the poll, the backgrounds, the mini
//! map, the player combo box, the load status and help label, the brush group, the seven tab groups,
//! the toolbar and viewport model, the camera's events and the hot keys), the destructor, the
//! tabs (`SelectTab`, `LeaveTab`, the full view), `Open`, `CopyData`, `UpdateKeyboard`,
//! `UpdateMouse`, the load thread's posts, the selection (`SelectUnit`, `DeselectUnit`, `DeselectFirstUnit`,
//! `ClearSelection`), `SetGameView`, `SetLoadText`, and the trigger-only save's report (Ctrl+S, once
//! `EEUIESaveScenarioTriggersOnly`) over the scenario's records.
//!
//! The UI thread updates the editor model and graphics reads snapshots. The
//! selection stores unit ids resolved by the host on each read. Host calls can
//! synchronously change tabs, so release model locks before calling out.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use ee_sim::scenario::fields::{
    EeScenarioConditionFields, EeScenarioEffectFields, EeScenarioObjectFields, EeScenarioTriggerFields,
};

use crate::screens::editor_players::SeplHost;

// ---- Editor handles and model fields

pub const EE_SCREENS_SEFM_EDGE_SCROLL: u32 = 1;
pub const EE_SCREENS_SEFM_POLL: u32 = 2;
pub(crate) const MINIMAP_INDEX: u32 = 0;
pub(crate) const MINIMAP_ID: u32 = 8;
pub(crate) const PLAYER_INDEX: u32 = 1;
pub(crate) const PLAYER_ID: u32 = 0x149;
/// Script row and ID of the status text that used to be a label.
pub(crate) const STATUS_INDEX: u32 = 2;
pub(crate) const STATUS_ID: u32 = 9;
pub(crate) const HELP_INDEX: u32 = 3;
pub(crate) const HELP_ID: u32 = 0x10;
/// The tab groups, by group (`kEditorTab*`): 12 .. 18.
pub const EE_SCREENS_SEFM_GROUP: u32 = 12;
pub const EE_SCREENS_SEFM_ZOOM_IN_EVENT: u32 = 36;
pub const EE_SCREENS_SEFM_ZOOM_OUT_EVENT: u32 = 37;
pub const EE_SCREENS_SEFM_REVOLVE_EVENT: u32 = 38;
pub const EE_SCREENS_SEFM_ROTATE_EVENT: u32 = 39;
pub const EE_SCREENS_SEFM_DISABLE_MOUSE_EVENT: u32 = 40;
pub const EE_SCREENS_SEFM_ENABLE_MOUSE_EVENT: u32 = 41;
pub const EE_SCREENS_SEFM_LOAD_THREAD: u32 = 43;
pub const EE_SCREENS_SEFM_CURRENT_TAB: u32 = 44;
pub const EE_SCREENS_SEFM_ENTITY_GROUP: u32 = 45;
pub const EE_SCREENS_SEFM_NUM_CARGO_UNITS: u32 = 46;
pub const EE_SCREENS_SEFM_ENTITY_GROUP_ENABLED: u32 = 47;
pub const EE_SCREENS_SEFM_B2B1: u32 = 48;
pub const EE_SCREENS_SEFM_B2B2: u32 = 49;
pub const EE_SCREENS_SEFM_SWITCHING: u32 = 50;
pub const EE_SCREENS_SEFM_SUSPENDED: u32 = 51;
pub const EE_SCREENS_SEFM_UI_HIDDEN: u32 = 52;
pub const EE_SCREENS_SEFM_WAS_UI_HIDDEN: u32 = 53;
pub const EE_SCREENS_SEFM_EXIT_AFTER_SAVE: u32 = 54;
/// The view rectangle saved by `Open` (left, top, right, bottom as `f32` bits): 55 .. 58.
pub const EE_SCREENS_SEFM_SAVED_VIEW: u32 = 55;
/// The bottom panel's rectangle (`mR1F0`, set by `CreateBackground`; `f32` bits): 59 .. 62.
pub const EE_SCREENS_SEFM_PANEL: u32 = 59;
const HANDLE_SLOTS: usize = EE_SCREENS_SEFM_CURRENT_TAB as usize;

mod hover;
mod model;
pub(crate) mod registry;
pub(crate) use model::{EditorBrush, EditorModel, SharedEditorModel};

// ---- Editor operations

pub const EE_SCREENS_SEFM_EXIT_EDITOR: u32 = 6;
pub const EE_SCREENS_SEFM_STORE_GROUP: u32 = 7;
pub const EE_SCREENS_SEFM_RESUME_GROUP: u32 = 8;
pub const EE_SCREENS_SEFM_POST_LOAD_EVENT: u32 = 9;
pub const EE_SCREENS_SEFM_POST_SHOW_LOADED: u32 = 10;
pub const EE_SCREENS_SEFM_SELECT_UNIT: u32 = 16;
pub const EE_SCREENS_SEFM_DESELECT_UNIT: u32 = 17;
pub const EE_SCREENS_SEFM_DESELECT_FIRST: u32 = 18;
pub const EE_SCREENS_SEFM_CLEAR_SELECTION: u32 = 19;
pub const EE_SCREENS_SEFM_SET_GAME_VIEW: u32 = 20;
pub const EE_SCREENS_SEFM_SAVE_TRIGGERS: u32 = 22;
/// `<NONE>`, the music file name the constructor gives the form.
pub const EE_SCREENS_SEFM_IDS_SE_MAP_NONE: u32 = 20009;

// ---- the form's host (`ee_screenscpp_sefm`)

/// Build the edge scroll and poll into the two output handles.
pub const EE_SCREENS_SEFM_OP_BASICS: u32 = 800;
/// The tab group i0 (`kEditorTab*`) made from the index *p1 (advanced) -> into p0 (NULL for another group).
pub const EE_SCREENS_SEFM_OP_TAB_GROUP: u32 = 806;
/// The quick save/load action (`EESEAQuickSaveLoad` over the scenario extension) -> into p0.
pub const EE_SCREENS_SEFM_OP_QUICK_ACTION: u32 = 808;
/// A screen event of code i0 (`EECreateScreenEvent`) / an `EESEERust` of kind i0 over the object p1 -> into p0.
pub const EE_SCREENS_SEFM_OP_SCREEN_EVENT: u32 = 811;
pub const EE_SCREENS_SEFM_OP_SEE_EVENT: u32 = 812;
/// The form's mouse wheel event (i0 = 0) or middle button's pressed and unpressed events (i0 = 1) set to p0.
#[cfg(test)]
pub const EE_SCREENS_SEFM_OP_MOUSE_EVENT: u32 = 813;
/// A hot key (`UIHotKey`) on the key i0 (`KEY_*`) with the just-pressed, pressed and just-unpressed events (three
/// words at p0) added to the form p1's group 0.
#[cfg(test)]
pub const EE_SCREENS_SEFM_OP_HOT_KEY: u32 = 814;
/// The form p1's `AddHotKey(key i0, modifiers i1 and i2, none, the event p0 in event slot i3 & 3, group i3 >> 4,
/// false)`.
#[cfg(test)]
pub const EE_SCREENS_SEFM_OP_ADD_HOT_KEY: u32 = 815;
/// The grab scroll (`EECreateGrabScroll(1)`) -> into p0 / released (`EEReleaseGrabScroll(1)`).
#[cfg(test)]
pub const EE_SCREENS_SEFM_OP_GRAB_SCROLL: u32 = 816;
#[cfg(test)]
pub const EE_SCREENS_SEFM_OP_RELEASE_GRAB_SCROLL: u32 = 817;
/// p0 dereferenced as an event (i0 = 0), a bitmap (1), an action (2) or the edge scroll (3).
pub const EE_SCREENS_SEFM_OP_DEREFERENCE: u32 = 819;
/// Release the tab group (1) or poll (2) at p0.
pub const EE_SCREENS_SEFM_OP_DELETE: u32 = 820;
/// The tab group p0's member i0 (`EE_SCREENS_SEFM_GROUP_*`) with the point (f0, f1) or rectangle f.
pub const EE_SCREENS_SEFM_OP_GROUP_CALL: u32 = 821;
/// The game's render list set to its base object (i0 = 1, the full view) or every object (0).
pub const EE_SCREENS_SEFM_OP_RENDER_LIST: u32 = 822;
/// Request the next editor frame.
pub const EE_SCREENS_SEFM_OP_REDRAW_ALL: u32 = 823;
/// The unit of id i0 (`EEUnitHandleResolve`) -> into p0 / the unit p0's id (`EEUnitHandleID`).
pub const EE_SCREENS_SEFM_OP_RESOLVE: u32 = 825;
pub const EE_SCREENS_SEFM_OP_UNIT_ID: u32 = 826;
/// The unit p0's editor selection flag set to i0, then referenced (i1 = 1) or dereferenced (i1 = -1).
pub const EE_SCREENS_SEFM_OP_UNIT_SELECT: u32 = 827;
/// -> whether the unit p0 is placed and has cargo room or cargo.
pub const EE_SCREENS_SEFM_OP_UNIT_CARGO: u32 = 828;
/// The unit tab p0's `ShowCargo(i0)` / `ShowUnitStatus(p1)`.
pub const EE_SCREENS_SEFM_OP_SHOW_CARGO: u32 = 829;
pub const EE_SCREENS_SEFM_OP_SHOW_STATUS: u32 = 830;
/// The game view set to f (`EESetGameViewRectangle`).
pub const EE_SCREENS_SEFM_OP_GAME_VIEW: u32 = 831;
/// The load thread: made over the form (i0 = 0, into p0), or p1's post i0 (`EE_SCREENS_SEFM_POST_*`) with p2.
pub const EE_SCREENS_SEFM_OP_LOAD_THREAD: u32 = 832;
/// -> whether the user interface is in the scenario editor; the world's active units rebuilt first (i0 = 1).
pub const EE_SCREENS_SEFM_OP_TEST_PREPARE: u32 = 833;
/// `Open`'s camera: the editor camera mode, the units refreshed, no sight updates, the editor's turn.
pub const EE_SCREENS_SEFM_OP_OPEN_CAMERA: u32 = 834;
/// `Open`'s world: the fade in, the player tab p0 refreshed, the music and ambient sounds paused, the edge scroll
/// p1's edges the window, the free camera, the view rectangle saved into f, the editor's game view, the mini map's
/// view.
pub const EE_SCREENS_SEFM_OP_OPEN_WORLD: u32 = 836;
/// `Open`'s end: the scenario's camera move off, the mini map redrawn, `UIForm::Open`.
pub const EE_SCREENS_SEFM_OP_OPEN_FORM: u32 = 837;
/// The editor's exit action posted.
pub const EE_SCREENS_SEFM_OP_POST_EXIT: u32 = 839;
/// Update the placement ghost at the pointer.
pub const EE_SCREENS_SEFM_OP_PREVIEW_PLACEMENT: u32 = 840;
/// The edge scroll p0 updated at the mouse.
pub const EE_SCREENS_SEFM_OP_EDGE_SCROLL: u32 = 842;
/// -> the key i0 (`KEY_*`): 1 just pressed, 2 held (its value).
pub const EE_SCREENS_SEFM_OP_KEY: u32 = 845;
/// The terrain's grid mode stepped (backwards with i0 = 1).
pub const EE_SCREENS_SEFM_OP_GRID: u32 = 847;
/// -> the mouse's location on the form into f0, f1.
pub const EE_SCREENS_SEFM_OP_MOUSE: u32 = 851;
/// -> the scenario's list i0 (`LIST_*`) count / its record i1's numbers (its `EeScenario*Fields`) into p0, NULL
/// for none.
pub const EE_SCREENS_SEFM_OP_SM_COUNT: u32 = 852;
pub const EE_SCREENS_SEFM_OP_SM_RECORD: u32 = 853;
/// -> the bytes of the list i0's record i1's name (i2 = 0) or description (1) into the p0 buffer of i3 bytes: the
/// length (more than i3: call again), -1 for no record.
pub const EE_SCREENS_SEFM_OP_SM_TEXT: u32 = 854;
/// -> the length of the record i1's vector i0 (`VEC_*`) / its element i2 into i0 .. i2.
pub const EE_SCREENS_SEFM_OP_SM_VEC_LEN: u32 = 855;
pub const EE_SCREENS_SEFM_OP_SM_VEC_AT: u32 = 856;
/// The scenario's triggers saved to ScenarioTriggers.scn -> the open's result / the report's i0 bytes at p0
/// written to ScenarioTriggers.txt (a text file).
pub const EE_SCREENS_SEFM_OP_REPORT_SAVE: u32 = 857;
pub const EE_SCREENS_SEFM_OP_REPORT_WRITE: u32 = 858;

/// A tab group's members (`EE_SCREENS_SEFM_OP_GROUP_CALL`).
pub const EE_SCREENS_SEFM_GROUP_UPDATE: i32 = 0;
pub const EE_SCREENS_SEFM_GROUP_LEAVE: i32 = 1;
pub const EE_SCREENS_SEFM_GROUP_DISABLE: i32 = 3;
pub const EE_SCREENS_SEFM_GROUP_LOAD: i32 = 4;
pub const EE_SCREENS_SEFM_GROUP_ENTER: i32 = 5;
pub const EE_SCREENS_SEFM_GROUP_STORE: i32 = 6;
pub const EE_SCREENS_SEFM_GROUP_ENABLE: i32 = 7;
pub const EE_SCREENS_SEFM_GROUP_MOUSE_MOVE: i32 = 8;
pub const EE_SCREENS_SEFM_GROUP_UPDATE_KEYS: i32 = 9;

/// The load thread's posts (`EE_SCREENS_SEFM_OP_LOAD_THREAD`).
pub const EE_SCREENS_SEFM_POST_401: i32 = 1;
pub const EE_SCREENS_SEFM_POST_404: i32 = 2;
pub const EE_SCREENS_SEFM_POST_405: i32 = 3;
pub const EE_SCREENS_SEFM_POST_40B: i32 = 4;
pub const EE_SCREENS_SEFM_POST_40C: i32 = 5;

/// The scenario's lists (`EE_SCREENS_SEFM_OP_SM_*`).
pub const EE_SCREENS_SEFM_LIST_TRIGGERS: i32 = 0;
pub const EE_SCREENS_SEFM_LIST_CONDITIONS: i32 = 1;
pub const EE_SCREENS_SEFM_LIST_EFFECTS: i32 = 2;
pub const EE_SCREENS_SEFM_LIST_OBJECTS: i32 = 3;
pub const EE_SCREENS_SEFM_LIST_AREAS: i32 = 4;
/// A record's vectors: a trigger's condition wrappers (not, condition, operator), its effect wrappers (delay,
/// effect, operator), an effect's objects.
pub const EE_SCREENS_SEFM_VEC_CONDITIONS: i32 = 0;
pub const EE_SCREENS_SEFM_VEC_EFFECTS: i32 = 1;
pub const EE_SCREENS_SEFM_VEC_OBJECTS: i32 = 2;

/// The keys the form reads or binds (the host's table of `kKey*`).
pub const EE_SCREENS_SEFM_KEY_SEMICOLON: i32 = 0;
pub const EE_SCREENS_SEFM_KEY_SLASH: i32 = 1;
pub const EE_SCREENS_SEFM_KEY_T: i32 = 2;
pub const EE_SCREENS_SEFM_KEY_SHIFT: i32 = 3;
pub const EE_SCREENS_SEFM_KEY_ALT: i32 = 4;
/// `1` .. `8`: 5 .. 12.
pub const EE_SCREENS_SEFM_KEY_1: i32 = 5;
pub const EE_SCREENS_SEFM_KEY_RBRACKET: i32 = 13;
pub const EE_SCREENS_SEFM_KEY_LBRACKET: i32 = 14;
pub const EE_SCREENS_SEFM_KEY_GRAVE: i32 = 15;
pub const EE_SCREENS_SEFM_KEY_HOME: i32 = 16;
pub const EE_SCREENS_SEFM_KEY_S: i32 = 17;
pub const EE_SCREENS_SEFM_KEY_L: i32 = 18;
pub const EE_SCREENS_SEFM_KEY_TAB: i32 = 19;
pub const EE_SCREENS_SEFM_KEY_D: i32 = 20;
pub const EE_SCREENS_SEFM_KEY_CONTROL: i32 = 21;
pub const EE_SCREENS_SEFM_KEY_NONE: i32 = 22;
pub const EE_SCREENS_SEFM_KEY_COUNT: i32 = 23;

/// The trigger-only save event's kind (`EESEERust`: Ctrl+S runs `EE_SCREENS_SEFM_SAVE_TRIGGERS`).
pub const EE_SCREENS_SEE_SAVE_TRIGGERS_ONLY: u32 = 17;

/// One editor tab (0x4c46d0): its group, its order along the bottom, its help string, the normal and pressed corners
/// in the button texture, its control group, whether it is a full view and whether it paints with the brush.
#[derive(Clone, Copy, Debug)]
pub struct EditorTab {
    pub group: u32,
    pub order: u32,
    pub help: u32,
    pub normal: [f32; 2],
    pub pressed: [f32; 2],
    pub flag: u32,
    pub full_view: bool,
    pub brush: bool,
}

const fn tab(
    group: u32,
    help: u32,
    normal: [f32; 2],
    pressed: [f32; 2],
    flag: u32,
    full_view: bool,
    brush: bool,
) -> EditorTab {
    EditorTab { group, order: group, help, normal, pressed, flag, full_view, brush }
}

/// `sEditorTabs` (0x4c46d0): map, elevation, terrain, units, triggers, players, instructions.
pub const EDITOR_TABS: [EditorTab; 7] = [
    tab(0, 0x213a, [0.0, 50.0], [32.0, 50.0], 1, false, false),
    tab(1, 0x213b, [128.0, 50.0], [160.0, 50.0], 2, false, true),
    tab(2, 0x213c, [64.0, 50.0], [96.0, 50.0], 3, false, true),
    tab(3, 0x213d, [0.0, 82.0], [32.0, 82.0], 6, false, false),
    tab(4, 0x213e, [192.0, 50.0], [224.0, 50.0], 14, false, false),
    tab(5, 0x1b61, [64.0, 82.0], [96.0, 82.0], 4, true, false),
    tab(6, 0x2143, [128.0, 82.0], [160.0, 82.0], 7, true, false),
];

/// One tool bar button (0x4c47b0): its id, its location, the normal and pressed corners, its help string.
#[derive(Clone, Copy, Debug)]
pub struct ToolbarButton {
    pub id: u32,
    pub x: u32,
    pub y: u32,
    pub normal: [u32; 2],
    pub pressed: [u32; 2],
    pub help: u32,
}

const fn tool(id: u32, x: u32, normal: [u32; 2], pressed: [u32; 2], help: u32) -> ToolbarButton {
    ToolbarButton { id, x, y: 0x2e0, normal, pressed, help }
}

/// `sToolbarButtons`: quick load, quick save, save, load, test, exit.
pub const TOOLBAR_BUTTONS: [ToolbarButton; 6] = [
    tool(0xc, 0x287, [0x80, 0x72], [0xa0, 0x72], 0x2140),
    tool(0xd, 0x2aa, [0x00, 0xc4], [0x20, 0xc4], 0x2141),
    tool(0xb, 0x2cd, [0x40, 0x72], [0x60, 0x72], 0x1b59),
    tool(0xa, 0x2f0, [0x00, 0x72], [0x20, 0x72], 0x1b58),
    tool(0xe, 0x313, [0x40, 0xc4], [0x60, 0xc4], 0x2142),
    tool(0xf, 0x336, [0x80, 0xc4], [0xa0, 0xc4], 0x213f),
];

pub(crate) const TOOLBAR_QUICK_LOAD: u32 = 12;
pub(crate) const TOOLBAR_QUICK_SAVE: u32 = 13;
pub(crate) const TOOLBAR_ROWS: u32 = EDITOR_TABS.len() as u32 + TOOLBAR_BUTTONS.len() as u32 + 2;
pub(crate) const CIV_LEFT: u32 = 307;
pub(crate) const TAB_BASE: u32 = 220;
pub(crate) const HIDE_UI: u32 = crate::screens::editor_ids::EE_SCREENS_SE_SCENARIO_EDITOR_HIDE_UI_CHECK_BOX as u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarRow {
    Tab(usize),
    CivBuilder,
    Button(usize),
    HideUi,
}

impl ToolbarRow {
    pub(crate) fn at(start: u32, index: u32) -> Option<Self> {
        let offset = index.checked_sub(start)? as usize;
        let tabs = EDITOR_TABS.len();
        Some(match offset {
            i if i < tabs => Self::Tab(i),
            i if i == tabs => Self::CivBuilder,
            i if i < tabs + 1 + TOOLBAR_BUTTONS.len() => Self::Button(i - tabs - 1),
            i if i == tabs + 1 + TOOLBAR_BUTTONS.len() => Self::HideUi,
            _ => return None,
        })
    }

    pub(crate) fn id(self) -> u32 {
        match self {
            Self::Tab(i) => TAB_BASE + i as u32,
            Self::CivBuilder => CIV_BUILDER_ID,
            Self::Button(i) => TOOLBAR_BUTTONS[i].id,
            Self::HideUi => HIDE_UI,
        }
    }

    pub(crate) fn visible(self, state: &EditorModel) -> bool {
        self != Self::HideUi || state.current_tab == 4
    }
}

/// The mini map's size and the screen height (0x444f88, 0x44507c).
pub(crate) const MINIMAP_SIZE: f32 = 169.84;
pub(crate) const MINIMAP_BORDER: f32 = 3.0;
pub(crate) const MINIMAP_RECT: [f32; 4] =
    [1024.0 - MINIMAP_SIZE, SCREEN_HEIGHT - MINIMAP_SIZE, 1023.0, SCREEN_HEIGHT - 1.0];
const SCREEN_HEIGHT: f32 = 768.0;
/// The bottom panel (`CreateBackground`).
pub const PANEL: [f32; 4] = [0.0, 606.0, 1023.0, 767.0];

/// The editor's width: the game window's (logical) width, at least the original's 1024 (issue #8). The original laid
/// the editor out for a 1024 x 768 screen; on a wider window its controls keep their places on the left while the
/// game view, the bottom panels and the paint areas reach the right edge (else that strip kept whatever was drawn
/// there before: the loading screen). The unit tests' hosts are 1024 wide.
pub(crate) fn editor_width() -> f32 {
    #[cfg(not(test))]
    let width = crate::screens::obj_direct::game_window_width() as f32;
    #[cfg(test)]
    let width = 1024.0f32;
    width.max(1024.0)
}

/// The civilization builder's button's id and help string, its normal and pressed sources.
pub(crate) const CIV_BUILDER_ID: u32 = 17;
pub const EE_SCREENS_SEFM_IDS_CIVILIZATION_BUILDER_TOOL: u32 = 8537;
/// What `EE_SCREENS_SEFM_OP_DEREFERENCE` releases.
const DEREF_EVENT: i32 = 0;
const DEREF_ACTION: i32 = 1;
const DEREF_SCROLL: i32 = 2;
/// Numbered groups from the shared toolbar (0) through the trigger tab (14).
pub(crate) const EDITOR_GROUP_COUNT: u32 = 15;

// the scenario's records (`ee_sim scenario::ids`; the host static_asserts them)
const CONDITION_OBJECT: u32 = 1;
const CONDITION_PLAYER_ATTRIBUTE: u32 = 2;
const EFFECT_NONE: u32 = 0;
const EFFECT_OBJECT: u32 = 1;
const EFFECT_PLAYER: u32 = 2;
const OBJECT_ACTION_CLASS_NAME: u32 = 10;
const OBJECT_ACTION_CLASS_ATTRIBUTE: u32 = 12;
const PLAYER_ACTION_MODIFY_TECH_TREE: u32 = 5;
const OPERATOR_AND: i32 = 1;
const OPERATOR_OR: i32 = 2;

fn op<H: SeplHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], i: [i32; 4], f: [f32; 4]) -> i32 {
    let (mut i, mut f) = (i, f);
    h.op(op, p, &mut i, &mut f)
}

/// An op whose result is a pointer written to p0.
fn make<H: SeplHost + ?Sized>(h: &mut H, code: u32, p: [usize; 2], i: [i32; 4], f: [f32; 4]) -> usize {
    let mut out = 0usize;
    op(h, code, [&mut out as *mut usize as usize, p[0], p[1]], i, f);
    out
}

/// The main form can defer its first tab until the UI thread has installed it.
/// Keyboard shortcuts share the toolbar commands with the iced actions.
pub trait EditorFormHost: SeplHost {
    fn post_initial_tab(&mut self, tab: &EditorTab) -> bool;
    fn quick_file(&mut self, save: bool);
    /// Bind borrowed events in just-pressed, pressed, just-unpressed order.
    fn shortcut(&mut self, form: &EditorForm, group: u32, key: i32, modifiers: [i32; 2], events: [usize; 3]);
}

/// The editor form.
pub struct EditorForm {
    /// Stable key of the world form that owns this editor.
    shell: usize,
    handles: [AtomicUsize; HANDLE_SLOTS],
    /// The form owns one quick-save file action, shared by Quick Save and Quick Load.
    pub(crate) quick_action: AtomicUsize,
    pub(crate) model: SharedEditorModel,
    #[cfg(not(test))]
    pub(crate) shortcuts: Mutex<super::hud_shortcuts::Groups>,
    /// the selected units' ids (`mSelectedUnits`, in its order)
    selected: Mutex<Vec<u32>>,
}

impl EditorForm {
    pub fn new(shell: usize) -> Self {
        EditorForm {
            shell,
            model: SharedEditorModel::default(),
            #[cfg(not(test))]
            shortcuts: Mutex::default(),
            quick_action: AtomicUsize::default(),
            handles: core::array::from_fn(|_| AtomicUsize::new(0)),
            selected: Mutex::new(Vec::new()),
        }
    }

    /// The form registered with the editor shortcut owner.
    pub fn shell(&self) -> usize {
        self.shell
    }

    pub fn get(&self, slot: u32) -> usize {
        match self.handles.get(slot as usize) {
            Some(handle) => handle.load(Ordering::Relaxed),
            None => self.model().slot(slot),
        }
    }

    pub fn set(&self, slot: u32, value: usize) {
        match self.handles.get(slot as usize) {
            Some(handle) => handle.store(value, Ordering::Relaxed),
            None => self.model().set_slot(slot, value),
        }
    }

    // Host operations can reenter the form. Drop each guard before calling out.
    fn model(&self) -> std::sync::MutexGuard<'_, EditorModel> {
        self.model.lock()
    }

    pub(crate) fn snapshot(&self) -> EditorModel {
        self.model().clone()
    }

    fn current_tab(&self) -> &'static EditorTab {
        &EDITOR_TABS[self.model().current_tab.min(6)]
    }

    /// The current tab's group.
    fn group(&self) -> usize {
        self.get(EE_SCREENS_SEFM_GROUP + self.current_tab().group)
    }

    fn group_call<H: SeplHost + ?Sized>(&self, h: &mut H, which: i32, f: [f32; 4]) {
        let g = self.group();
        op(h, EE_SCREENS_SEFM_OP_GROUP_CALL, [g, 0, 0], [which, 0, 0, 0], f);
    }

    fn unit_screen(&self) -> usize {
        self.get(EE_SCREENS_SEFM_GROUP + 3)
    }

    /// The saved view rectangle (`mR1E0`).
    pub fn saved_view(&self) -> [f32; 4] {
        self.model().saved_view
    }

    pub fn selected_count(&self) -> usize {
        self.selected.lock().map_or(0, |s| s.len())
    }

    /// The selected unit `index`'s id (`EEUnitHandle`'s `kNone` past the end).
    pub fn selected_id(&self, index: usize) -> u32 {
        self.selected.lock().ok().and_then(|s| s.get(index).copied()).unwrap_or(u32::MAX)
    }

    fn resolve<H: SeplHost + ?Sized>(h: &mut H, id: u32) -> usize {
        make(h, EE_SCREENS_SEFM_OP_RESOLVE, [0, 0], [id as i32, 0, 0, 0], [0.0; 4])
    }

    fn first_unit<H: SeplHost + ?Sized>(&self, h: &mut H) -> usize {
        match self.selected.lock().ok().and_then(|s| s.first().copied()) {
            Some(id) => Self::resolve(h, id),
            None => 0,
        }
    }

    // ---- the constructor

    /// The constructor's controls and events (after `SetRectangle`; the civilization and the music name are the
    /// shell's), the map tab checked last.
    pub fn build<H: EditorFormHost + ?Sized>(&self, h: &mut H) {
        let mut basics = [0usize; 2];
        op(h, EE_SCREENS_SEFM_OP_BASICS, [basics.as_mut_ptr() as usize, self.shell, 0], [0; 4], [0.0; 4]);
        for (k, slot) in [EE_SCREENS_SEFM_EDGE_SCROLL, EE_SCREENS_SEFM_POLL].into_iter().enumerate() {
            self.set(slot, basics[k]);
        }
        {
            let mut state = self.model();
            state.entity_group_enabled = false;
            state.entity_group = 0;
            state.b2b1 = false;
            state.b2b2 = false;
            state.panel = PANEL;
        }
        self.set(EE_SCREENS_SEFM_LOAD_THREAD, 0);

        // The first four logical rows belong to the minimap, player, status and help.
        let mut index = HELP_INDEX + 1;
        self.create_panels(h, &mut index);
        self.quick_action.store(make(h, EE_SCREENS_SEFM_OP_QUICK_ACTION, [0, 0], [0; 4], [0.0; 4]), Ordering::Relaxed);
        {
            let mut state = self.model();
            state.toolbar_start = Some(index);
            state.entity_group = EDITOR_TABS[0].flag;
            state.current_tab = 0;
        }

        self.create_camera_keys(h);

        {
            let mut state = self.model();
            state.switching = false;
            state.suspended = false;
            state.ui_hidden = false;
            state.cargo_units = 0;
            state.exit_after_save = false;
        }
        if !h.post_initial_tab(&EDITOR_TABS[0]) {
            self.select_tab(h, EDITOR_TABS[0].flag, 0);
        }
    }

    fn screen_event<H: SeplHost + ?Sized>(h: &mut H, code: u32) -> usize {
        make(h, EE_SCREENS_SEFM_OP_SCREEN_EVENT, [0, 0], [code as i32, 0, 0, 0], [0.0; 4])
    }

    /// Camera keys, trigger-only save and load, and debug shortcuts.
    fn create_camera_keys<H: EditorFormHost + ?Sized>(&self, h: &mut H) {
        use crate::screens::camera::*;
        use crate::screens::main_game::{
            EE_SCREENS_MG_DUMP_MEDIA_EDITOR, EE_SCREENS_MG_DUMP_MEDIA_EDITOR_ALL, EE_SCREENS_MG_TOGGLE_HIDDEN,
        };
        use crate::screens::scenario_editor::{EE_SCREENS_SE_HOME_ROTATION, EE_SCREENS_SE_LOAD_TRIGGERS_ONLY};
        let zoom_in = Self::screen_event(h, EE_SCREENS_CAM_ZOOM_IN);
        self.set(EE_SCREENS_SEFM_ZOOM_IN_EVENT, zoom_in);
        let hot = |h: &mut H, key: i32, events: [usize; 3]| {
            h.shortcut(self, 0, key, [EE_SCREENS_SEFM_KEY_NONE; 2], events);
        };
        hot(h, EE_SCREENS_SEFM_KEY_RBRACKET, [0, zoom_in, 0]);
        let zoom_out = Self::screen_event(h, EE_SCREENS_CAM_ZOOM_OUT);
        self.set(EE_SCREENS_SEFM_ZOOM_OUT_EVENT, zoom_out);
        hot(h, EE_SCREENS_SEFM_KEY_LBRACKET, [0, zoom_out, 0]);
        let disable = Self::screen_event(h, EE_SCREENS_CAM_DISABLE_MOUSE_MOVE);
        let enable = Self::screen_event(h, EE_SCREENS_CAM_ENABLE_MOUSE_MOVE);
        let revolve = Self::screen_event(h, EE_SCREENS_CAM_REVOLVE);
        let rotate = Self::screen_event(h, EE_SCREENS_CAM_ROTATE);
        self.set(EE_SCREENS_SEFM_DISABLE_MOUSE_EVENT, disable);
        self.set(EE_SCREENS_SEFM_ENABLE_MOUSE_EVENT, enable);
        self.set(EE_SCREENS_SEFM_REVOLVE_EVENT, revolve);
        self.set(EE_SCREENS_SEFM_ROTATE_EVENT, rotate);
        hot(h, EE_SCREENS_SEFM_KEY_GRAVE, [disable, rotate, enable]);
        let home = Self::screen_event(h, EE_SCREENS_SE_HOME_ROTATION);
        hot(h, EE_SCREENS_SEFM_KEY_HOME, [home, 0, 0]);
        op(h, EE_SCREENS_SEFM_OP_DEREFERENCE, [home, 0, 0], [DEREF_EVENT, 0, 0, 0], [0.0; 4]);

        let add = |h: &mut H, key: i32, mods: [i32; 2], slot: usize, group: u32, event: usize| {
            let mut events = [0; 3];
            events[slot] = event;
            h.shortcut(self, group, key, mods, events);
            if event != 0 {
                op(h, EE_SCREENS_SEFM_OP_DEREFERENCE, [event, 0, 0], [DEREF_EVENT, 0, 0, 0], [0.0; 4]);
            }
        };
        let ctrl = [EE_SCREENS_SEFM_KEY_CONTROL, EE_SCREENS_SEFM_KEY_NONE];
        let save = make(
            h,
            EE_SCREENS_SEFM_OP_SEE_EVENT,
            [0, 0],
            [EE_SCREENS_SEE_SAVE_TRIGGERS_ONLY as i32, 0, 0, 0],
            [0.0; 4],
        );
        add(h, EE_SCREENS_SEFM_KEY_S, ctrl, 2, 0, save);
        let load = Self::screen_event(h, EE_SCREENS_SE_LOAD_TRIGGERS_ONLY);
        add(h, EE_SCREENS_SEFM_KEY_L, ctrl, 2, 0, load);
        let toggle = Self::screen_event(h, EE_SCREENS_MG_TOGGLE_HIDDEN);
        add(h, EE_SCREENS_SEFM_KEY_TAB, [EE_SCREENS_SEFM_KEY_NONE; 2], 0, 0, toggle);
        let dump = Self::screen_event(h, EE_SCREENS_MG_DUMP_MEDIA_EDITOR);
        add(h, EE_SCREENS_SEFM_KEY_D, ctrl, 2, 1, dump);
        let dump_all = Self::screen_event(h, EE_SCREENS_MG_DUMP_MEDIA_EDITOR_ALL);
        add(h, EE_SCREENS_SEFM_KEY_D, [EE_SCREENS_SEFM_KEY_CONTROL, EE_SCREENS_SEFM_KEY_SHIFT], 2, 1, dump_all);
    }

    /// `CreatePanels`: the brush group and the seven tab groups.
    fn create_panels<H: SeplHost + ?Sized>(&self, h: &mut H, index: &mut u32) {
        let shell = self.shell;
        // Brush rows share the form's logical index space with the remaining toolkit controls.
        self.model().brush_start = Some(*index);
        *index += 1 + crate::screens::editor_brush::BrushRow::PRESETS;
        // The old form allocated Undo and Redo without adding them to the form or a group.
        // Their two holes remain part of the script's stable index space.
        *index += 2;
        for t in &EDITOR_TABS {
            let idx = index as *mut u32 as usize;
            let g = make(h, EE_SCREENS_SEFM_OP_TAB_GROUP, [shell, idx], [t.group as i32, 0, 0, 0], [0.0; 4]);
            self.set(EE_SCREENS_SEFM_GROUP + t.group, g);
        }
    }

    /// The destructor's releases and deletes, in the original's order.
    pub fn destroy<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let deref = |h: &mut H, p: usize, kind: i32| {
            op(h, EE_SCREENS_SEFM_OP_DEREFERENCE, [p, 0, 0], [kind, 0, 0, 0], [0.0; 4]);
        };
        let delete = |h: &mut H, p: usize, kind: i32| {
            if p != 0 {
                op(h, EE_SCREENS_SEFM_OP_DELETE, [p, 0, 0], [kind, 0, 0, 0], [0.0; 4]);
            }
        };
        for (slot, kind) in [
            (EE_SCREENS_SEFM_REVOLVE_EVENT, DEREF_EVENT),
            (EE_SCREENS_SEFM_ROTATE_EVENT, DEREF_EVENT),
            (EE_SCREENS_SEFM_ENABLE_MOUSE_EVENT, DEREF_EVENT),
            (EE_SCREENS_SEFM_DISABLE_MOUSE_EVENT, DEREF_EVENT),
            (EE_SCREENS_SEFM_EDGE_SCROLL, DEREF_SCROLL),
        ] {
            deref(h, self.get(slot), kind);
        }
        for i in 0..7 {
            delete(h, self.get(EE_SCREENS_SEFM_GROUP + i), 1);
        }
        deref(h, self.quick_action.swap(0, Ordering::Relaxed), DEREF_ACTION);
        delete(h, self.get(EE_SCREENS_SEFM_POLL), 2);
        deref(h, self.get(EE_SCREENS_SEFM_ZOOM_IN_EVENT), DEREF_EVENT);
        deref(h, self.get(EE_SCREENS_SEFM_ZOOM_OUT_EVENT), DEREF_EVENT);
    }

    // ---- the tabs

    /// `LeaveTab`: the brush highlight off, the group left (unless switching), its controls disabled.
    pub fn leave_tab<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.model().brush.shown = false;
        if !self.model().switching {
            self.group_call(h, EE_SCREENS_SEFM_GROUP_LEAVE, [0.0; 4]);
        }
        self.model().entity_group_enabled = false;
    }

    /// `SelectTab(flag, tab)`: the full view entered or left, the tab's controls enabled, its group entered and
    /// loaded, the brush highlight on for a painting tab.
    pub fn select_tab<H: SeplHost + ?Sized>(&self, h: &mut H, flag: u32, tab: usize) {
        let Some(next) = EDITOR_TABS.get(tab) else { return };
        let (from, to) = (self.current_tab().full_view, next.full_view);
        if from && !to {
            self.leave_full_view(h);
        } else if !from && to {
            self.enter_full_view(h);
        }
        self.leave_tab(h);
        {
            let mut state = self.model();
            state.current_tab = tab;
            state.enable_group(flag);
            if tab == 4 {
                state.viewport.enter_triggers(editor_width());
            }
        }
        self.group_call(h, EE_SCREENS_SEFM_GROUP_ENTER, [0.0; 4]);
        self.group_call(h, EE_SCREENS_SEFM_GROUP_LOAD, [0.0; 4]);
        if self.current_tab().brush {
            self.model().brush.shown = true;
        }
    }

    /// `EnterFullView` / `LeaveFullView`: the game's render list, the mini map hidden or shown, everything redrawn.
    pub fn enter_full_view<H: SeplHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SEFM_OP_RENDER_LIST, [0; 3], [1, 0, 0, 0], [0.0; 4]);
        self.model().minimap_visible = false;
        op(h, EE_SCREENS_SEFM_OP_REDRAW_ALL, [0; 3], [0; 4], [0.0; 4]);
    }

    pub fn leave_full_view<H: SeplHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SEFM_OP_RENDER_LIST, [0; 3], [0; 4], [0.0; 4]);
        self.model().minimap_visible = true;
        op(h, EE_SCREENS_SEFM_OP_REDRAW_ALL, [0; 3], [0; 4], [0.0; 4]);
    }

    /// `ExitEditor(test)`: back on the map tab, the load thread asked to test the scenario (from the editor or the
    /// game) or to quit; the form suspended.
    pub fn exit_editor<H: SeplHost + ?Sized>(&self, h: &mut H, test: bool) {
        self.select_tab(h, EDITOR_TABS[0].flag, 0);
        self.model().switching = true;
        let post = if test {
            if op(h, EE_SCREENS_SEFM_OP_TEST_PREPARE, [0; 3], [1, 0, 0, 0], [0.0; 4]) != 0 {
                EE_SCREENS_SEFM_POST_404
            } else {
                EE_SCREENS_SEFM_POST_405
            }
        } else {
            EE_SCREENS_SEFM_POST_401
        };
        self.post(h, post, 0);
        self.set(EE_SCREENS_SEFM_LOAD_THREAD, 0);
        {
            let mut state = self.model();
            state.switching = false;
            state.suspended = true;
        }
    }

    fn post<H: SeplHost + ?Sized>(&self, h: &mut H, post: i32, object: usize) {
        let thread = self.get(EE_SCREENS_SEFM_LOAD_THREAD);
        op(h, EE_SCREENS_SEFM_OP_LOAD_THREAD, [0, thread, object], [post, 0, 0, 0], [0.0; 4]);
    }

    /// `PostLoadEvent` (`Post40B`) / `PostShowLoadedObject` (`Post40C`): the form suspended, the object passed on.
    pub fn post_suspended<H: SeplHost + ?Sized>(&self, h: &mut H, post: i32, object: usize) {
        self.model().suspended = true;
        self.post(h, post, object);
    }

    /// `ResumeCurrentGroup`: the form resumed, the group loaded again.
    pub fn resume_group<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.model().suspended = false;
        self.group_call(h, EE_SCREENS_SEFM_GROUP_LOAD, [0.0; 4]);
    }

    /// `RefreshCurrentGroup`: the group stores its settings.
    pub fn store_group<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.group_call(h, EE_SCREENS_SEFM_GROUP_STORE, [0.0; 4]);
    }

    /// `SetGameView(rectangle, hidden)`: the game view set, the group disabled while the UI is hidden.
    pub fn set_game_view<H: SeplHost + ?Sized>(&self, h: &mut H, r: [f32; 4], hidden: bool) {
        op(h, EE_SCREENS_SEFM_OP_GAME_VIEW, [0; 3], [0; 4], r);
        self.model().ui_hidden = hidden;
        let which = if hidden { EE_SCREENS_SEFM_GROUP_DISABLE } else { EE_SCREENS_SEFM_GROUP_ENABLE };
        self.group_call(h, which, [0.0; 4]);
    }

    /// `Open`: the editor camera, the load thread, the backgrounds, the full view, the paused music and ambient
    /// sounds, the editor's game view and mini map, the current tab entered and loaded; the exit action posted if a
    /// save asked to exit afterwards.
    pub fn open<H: SeplHost + ?Sized>(&self, h: &mut H) {
        {
            let mut state = self.model();
            state.switching = true;
            state.suspended = false;
        }
        op(h, EE_SCREENS_SEFM_OP_OPEN_CAMERA, [0; 3], [0; 4], [0.0; 4]);
        if self.get(EE_SCREENS_SEFM_LOAD_THREAD) == 0 {
            let t = make(h, EE_SCREENS_SEFM_OP_LOAD_THREAD, [0, self.shell], [0; 4], [0.0; 4]);
            self.set(EE_SCREENS_SEFM_LOAD_THREAD, t);
        }
        if self.current_tab().full_view {
            self.enter_full_view(h);
        } else {
            self.leave_full_view(h);
        }
        let (players, scroll) = (self.get(EE_SCREENS_SEFM_GROUP + 5), self.get(EE_SCREENS_SEFM_EDGE_SCROLL));
        let (mut i, mut f) = ([0i32; 4], [0.0f32; 4]);
        h.op(EE_SCREENS_SEFM_OP_OPEN_WORLD, [players, scroll, 0], &mut i, &mut f);
        self.model().saved_view = f;
        self.group_call(h, EE_SCREENS_SEFM_GROUP_ENTER, [0.0; 4]);
        self.group_call(h, EE_SCREENS_SEFM_GROUP_LOAD, [0.0; 4]);
        op(h, EE_SCREENS_SEFM_OP_OPEN_FORM, [0, self.shell, 0], [0; 4], [0.0; 4]);
        {
            let mut state = self.model();
            state.help = Default::default();
            state.switching = false;
            if !state.exit_after_save {
                return;
            }
        }
        op(h, EE_SCREENS_SEFM_OP_POST_EXIT, [0; 3], [0; 4], [0.0; 4]);
        self.model().exit_after_save = false;
    }

    /// Keep edge scrolling active throughout a brush stroke, except in full-view tabs.
    pub fn copy_data<H: SeplHost + ?Sized>(&self, h: &mut H) {
        {
            let mut state = self.model();
            state.was_ui_hidden = state.ui_hidden;
        }
        op(h, EE_SCREENS_SEFM_OP_PREVIEW_PLACEMENT, [0; 3], [0; 4], [0.0; 4]);
        self.group_call(h, EE_SCREENS_SEFM_GROUP_UPDATE, [0.0; 4]);
        if !self.current_tab().full_view {
            op(h, EE_SCREENS_SEFM_OP_EDGE_SCROLL, [self.get(EE_SCREENS_SEFM_EDGE_SCROLL), 0, 0], [0; 4], [0.0; 4]);
        }
    }

    fn key<H: SeplHost + ?Sized>(h: &mut H, key: i32) -> i32 {
        op(h, EE_SCREENS_SEFM_OP_KEY, [0; 3], [key, 0, 0, 0], [0.0; 4])
    }

    /// `UpdateKeyboard` before the form's own: `;` quick saves, `/` quick loads, T / Shift+T step the grid, 1-8 and
    /// Alt+1-8 pick a player while the player combo box is shown; else the group's keys. Returns whether the form's
    /// own runs (nothing handled, not suspended).
    pub fn update_keyboard<H: EditorFormHost + ?Sized>(&self, h: &mut H) -> bool {
        if self.model().suspended {
            return false;
        }
        let mut handled = false;
        if Self::key(h, EE_SCREENS_SEFM_KEY_SEMICOLON) & 1 != 0 {
            h.quick_file(true);
            handled = true;
        }
        if Self::key(h, EE_SCREENS_SEFM_KEY_SLASH) & 1 != 0 {
            h.quick_file(false);
            handled = true;
        }
        if Self::key(h, EE_SCREENS_SEFM_KEY_T) & 1 != 0 {
            let shift = Self::key(h, EE_SCREENS_SEFM_KEY_SHIFT) & 2 != 0;
            op(h, EE_SCREENS_SEFM_OP_GRID, [0; 3], [i32::from(shift), 0, 0, 0], [0.0; 4]);
            handled = true;
        }
        if self.model().player_selector.visible {
            let alt = Self::key(h, EE_SCREENS_SEFM_KEY_ALT);
            let mut player = 0;
            for k in 0..8 {
                if Self::key(h, EE_SCREENS_SEFM_KEY_1 + k) & 1 != 0 {
                    player = k + 1;
                }
            }
            if player > 0 {
                if alt & 2 != 0 {
                    player += 8;
                }
                if self.model().player_selector.select((player - 1) as usize) {
                    h.player_changed();
                }
                handled = true;
            }
        }
        if !handled {
            self.group_call(h, EE_SCREENS_SEFM_GROUP_UPDATE_KEYS, [0.0; 4]);
        }
        !handled
    }

    /// Deliver the current pointer to the active tab before processing camera gestures.
    pub fn update_mouse<H: SeplHost + ?Sized>(&self, h: &mut H) -> bool {
        if self.model().suspended {
            return false;
        }
        let (mut i, mut f) = ([0i32; 4], [0.0f32; 4]);
        h.op(EE_SCREENS_SEFM_OP_MOUSE, [0, self.shell, 0], &mut i, &mut f);
        self.group_call(h, EE_SCREENS_SEFM_GROUP_MOUSE_MOVE, f);
        true
    }

    // ---- the selection

    fn has_cargo<H: SeplHost + ?Sized>(h: &mut H, unit: usize) -> bool {
        op(h, EE_SCREENS_SEFM_OP_UNIT_CARGO, [unit, 0, 0], [0; 4], [0.0; 4]) != 0
    }

    fn mark<H: SeplHost + ?Sized>(h: &mut H, unit: usize, selected: bool, reference: i32) {
        op(h, EE_SCREENS_SEFM_OP_UNIT_SELECT, [unit, 0, 0], [i32::from(selected), reference, 0, 0], [0.0; 4]);
    }

    fn cargo_add(&self, delta: isize) -> isize {
        let mut state = self.model();
        state.cargo_units = state.cargo_units.wrapping_add(delta);
        state.cargo_units
    }

    fn show_cargo<H: SeplHost + ?Sized>(&self, h: &mut H, shown: bool) {
        op(h, EE_SCREENS_SEFM_OP_SHOW_CARGO, [self.unit_screen(), 0, 0], [i32::from(shown), 0, 0, 0], [0.0; 4]);
    }

    fn show_status<H: SeplHost + ?Sized>(&self, h: &mut H, unit: usize) {
        op(h, EE_SCREENS_SEFM_OP_SHOW_STATUS, [self.unit_screen(), unit, 0], [0; 4], [0.0; 4]);
    }

    /// `SelectUnit(unit)`: referenced and added; a placed carrier counts and shows the cargo panel; a lone unit's
    /// status shown.
    pub fn select_unit<H: SeplHost + ?Sized>(&self, h: &mut H, unit: usize) {
        let id = op(h, EE_SCREENS_SEFM_OP_UNIT_ID, [unit, 0, 0], [0; 4], [0.0; 4]) as u32;
        Self::mark(h, unit, true, 1);
        let count = {
            let mut s = self.selected.lock().unwrap_or_else(|e| e.into_inner());
            s.push(id);
            s.len()
        };
        if Self::has_cargo(h, unit) {
            self.cargo_add(1);
            self.show_cargo(h, true);
        }
        if count == 1 {
            self.show_status(h, unit);
        }
    }

    /// The selection's entry `k` removed.
    fn remove(&self, k: usize) {
        let mut s = self.selected.lock().unwrap_or_else(|e| e.into_inner());
        if k < s.len() {
            s.remove(k);
        }
    }

    /// `DeselectFirstUnit`: the first unit taken out (the cargo panel hidden with the last carrier), dereferenced,
    /// the next one's status shown.
    pub fn deselect_first<H: SeplHost + ?Sized>(&self, h: &mut H) {
        if self.selected_count() == 0 {
            return;
        }
        let unit = self.first_unit(h);
        Self::mark(h, unit, false, 0);
        self.remove(0);
        if unit != 0 && Self::has_cargo(h, unit) && self.cargo_add(-1) == 0 {
            self.show_cargo(h, false);
        }
        Self::mark(h, unit, false, -1);
        let first = self.first_unit(h);
        self.show_status(h, first);
    }

    /// `DeselectUnit(unit)`: its entry (the first resolving to it) taken out as `DeselectFirstUnit`; the status
    /// shown again only if it was the first.
    pub fn deselect_unit<H: SeplHost + ?Sized>(&self, h: &mut H, unit: usize) {
        let ids: Vec<u32> = self.selected.lock().map(|s| s.clone()).unwrap_or_default();
        let Some(k) = ids.iter().position(|&id| Self::resolve(h, id) == unit) else {
            return;
        };
        let found = Self::resolve(h, ids[k]);
        Self::mark(h, found, false, 0);
        let first = found == Self::resolve(h, ids[0]);
        if found != 0 && Self::has_cargo(h, found) && self.cargo_add(-1) == 0 {
            self.show_cargo(h, false);
        }
        self.remove(k);
        Self::mark(h, found, false, -1);
        if first {
            let next = self.first_unit(h);
            self.show_status(h, next);
        }
    }

    /// `ClearSelection`: every unit (from the last) unmarked and dereferenced, the cargo panel and the status
    /// hidden.
    pub fn clear_selection<H: SeplHost + ?Sized>(&self, h: &mut H) {
        loop {
            let last = self.selected.lock().ok().and_then(|s| s.last().copied());
            let Some(id) = last else { break };
            let unit = Self::resolve(h, id);
            Self::mark(h, unit, false, -1);
            let mut s = self.selected.lock().unwrap_or_else(|e| e.into_inner());
            s.pop();
        }
        self.model().cargo_units = 0;
        self.show_cargo(h, false);
        self.show_status(h, 0);
    }

    // ---- the trigger-only save (Ctrl+S)

    /// The scenario's triggers saved to ScenarioTriggers.scn and, if it opened, ScenarioTriggers.txt written with
    /// the report ([`trigger_report`]); the open's result.
    pub fn save_triggers<H: SeplHost + ?Sized>(h: &mut H) -> i32 {
        let result = op(h, EE_SCREENS_SEFM_OP_REPORT_SAVE, [0; 3], [0; 4], [0.0; 4]);
        if result == 0 {
            let text = trigger_report(&mut Records(h));
            op(
                h,
                EE_SCREENS_SEFM_OP_REPORT_WRITE,
                [text.as_ptr() as usize, 0, 0],
                [text.len() as i32, 0, 0, 0],
                [0.0; 4],
            );
        }
        result
    }
}

// ---- the trigger-only save's report over the scenario's records

/// The scenario's records as the report reads them.
pub trait ScenarioRecords {
    fn count(&mut self, list: i32) -> usize;
    fn trigger(&mut self, index: usize) -> Option<EeScenarioTriggerFields>;
    fn condition(&mut self, index: usize) -> Option<EeScenarioConditionFields>;
    fn effect(&mut self, index: usize) -> Option<EeScenarioEffectFields>;
    fn object(&mut self, index: usize) -> Option<EeScenarioObjectFields>;
    fn text(&mut self, list: i32, index: usize, which: i32) -> Vec<u8>;
    /// A record's vector (`EE_SCREENS_SEFM_VEC_*`): each element's three numbers (an effect's objects: the first).
    fn vec(&mut self, which: i32, index: usize) -> Vec<[i32; 3]>;
}

/// The records through the form's host.
pub struct Records<'a, H: SeplHost + ?Sized>(pub &'a mut H);

impl<H: SeplHost + ?Sized> Records<'_, H> {
    fn record(&mut self, list: i32, index: usize) -> usize {
        make(self.0, EE_SCREENS_SEFM_OP_SM_RECORD, [0, 0], [list, index as i32, 0, 0], [0.0; 4])
    }
}

impl<H: SeplHost + ?Sized> ScenarioRecords for Records<'_, H> {
    fn count(&mut self, list: i32) -> usize {
        op(self.0, EE_SCREENS_SEFM_OP_SM_COUNT, [0; 3], [list, 0, 0, 0], [0.0; 4]).max(0) as usize
    }
    fn trigger(&mut self, index: usize) -> Option<EeScenarioTriggerFields> {
        let id = ee_sim::ids::ScenarioElementId::from_raw(self.record(EE_SCREENS_SEFM_LIST_TRIGGERS, index) as u64)?;
        ee_sim::scenario::store::with_trigger(id, |t| t.mFields)
    }
    fn condition(&mut self, index: usize) -> Option<EeScenarioConditionFields> {
        let id = ee_sim::ids::ScenarioElementId::from_raw(self.record(EE_SCREENS_SEFM_LIST_CONDITIONS, index) as u64)?;
        ee_sim::scenario::store::with_condition(id, |c| c.mFields)
    }
    fn effect(&mut self, index: usize) -> Option<EeScenarioEffectFields> {
        let id = ee_sim::ids::ScenarioElementId::from_raw(self.record(EE_SCREENS_SEFM_LIST_EFFECTS, index) as u64)?;
        ee_sim::scenario::store::with_effect(id, |e| e.mFields)
    }
    fn object(&mut self, index: usize) -> Option<EeScenarioObjectFields> {
        let id = ee_sim::ids::ScenarioElementId::from_raw(self.record(EE_SCREENS_SEFM_LIST_OBJECTS, index) as u64)?;
        ee_sim::scenario::store::with_object(id, |o| o.mFields)
    }
    fn text(&mut self, list: i32, index: usize, which: i32) -> Vec<u8> {
        let mut out = vec![0u8; 256];
        loop {
            let cap = out.len();
            let n = op(
                self.0,
                EE_SCREENS_SEFM_OP_SM_TEXT,
                [out.as_mut_ptr() as usize, 0, 0],
                [list, index as i32, which, cap as i32],
                [0.0; 4],
            );
            if n < 0 {
                return Vec::new();
            }
            if n as usize <= cap {
                out.truncate(n as usize);
                return out;
            }
            out.resize(n as usize, 0);
        }
    }
    fn vec(&mut self, which: i32, index: usize) -> Vec<[i32; 3]> {
        let n = op(self.0, EE_SCREENS_SEFM_OP_SM_VEC_LEN, [0; 3], [which, index as i32, 0, 0], [0.0; 4]).max(0);
        (0..n)
            .map(|k| {
                let (mut i, mut f) = ([which, index as i32, k, 0], [0.0f32; 4]);
                self.0.op(EE_SCREENS_SEFM_OP_SM_VEC_AT, [0; 3], &mut i, &mut f);
                [i[0], i[1], i[2]]
            })
            .collect()
    }
}

/// C's `%ld` of a number (`long`: 32 bits on Windows).
fn ld(v: i32) -> String {
    v.to_string()
}

fn operator(out: &mut Vec<u8>, op: i32) {
    if op == OPERATOR_AND {
        out.extend_from_slice(b" AND");
    } else if op == OPERATOR_OR {
        out.extend_from_slice(b" OR");
    }
}

/// ScenarioTriggers.txt (`EEUIESaveScenarioTriggersOnly::ProcessEvent` 0x19ccc0): every trigger (name, description,
/// off, timed, looping, its conditions and effects), then the effects, conditions, objects and areas no trigger,
/// condition, effect or object uses, then the looping triggers' effects that set a name, a class attribute or the
/// tech tree each time.
pub fn trigger_report<R: ScenarioRecords + ?Sized>(r: &mut R) -> Vec<u8> {
    let mut out = Vec::new();
    let n_triggers = r.count(EE_SCREENS_SEFM_LIST_TRIGGERS);
    let n_conditions = r.count(EE_SCREENS_SEFM_LIST_CONDITIONS);
    let n_effects = r.count(EE_SCREENS_SEFM_LIST_EFFECTS);
    let n_objects = r.count(EE_SCREENS_SEFM_LIST_OBJECTS);
    let n_areas = r.count(EE_SCREENS_SEFM_LIST_AREAS);
    let conditions_of: Vec<Vec<[i32; 3]>> = (0..n_triggers).map(|t| r.vec(EE_SCREENS_SEFM_VEC_CONDITIONS, t)).collect();
    let effects_of: Vec<Vec<[i32; 3]>> = (0..n_triggers).map(|t| r.vec(EE_SCREENS_SEFM_VEC_EFFECTS, t)).collect();
    let line = |out: &mut Vec<u8>, parts: &[&[u8]]| {
        for p in parts {
            out.extend_from_slice(p);
        }
    };

    for t in 0..n_triggers {
        let Some(fields) = r.trigger(t) else { continue };
        let name = r.text(EE_SCREENS_SEFM_LIST_TRIGGERS, t, 0);
        line(&mut out, &[&name, b"\n"]);
        let text = r.text(EE_SCREENS_SEFM_LIST_TRIGGERS, t, 1);
        if !text.is_empty() {
            line(&mut out, &[b"Description:\n\"", &text, b"\"\n"]);
        }
        if !fields.mIsOn {
            out.extend_from_slice(b"\tTrigger starts OFF\n");
        }
        if fields.mConditionDuration != 0 {
            line(&mut out, &[b"\tConditions True for ", ld(fields.mConditionDuration as i32).as_bytes(), b"\n"]);
        }
        if fields.mIsLooping {
            out.extend_from_slice(b"\tLooping\n");
        }
        out.extend_from_slice(b"\tIf ");
        for &[not, value, oper] in &conditions_of[t] {
            if not != 0 {
                out.extend_from_slice(b" NOT");
            }
            if r.condition(value as u32 as usize).is_some() && (value as u32 as usize) < n_conditions {
                let name = r.text(EE_SCREENS_SEFM_LIST_CONDITIONS, value as u32 as usize, 0);
                line(&mut out, &[b" (", &name, b") "]);
            } else {
                out.extend_from_slice(b" (BAD CONDITION) ");
            }
            operator(&mut out, oper);
        }
        out.extend_from_slice(b"\n\tThen ");
        for &[delay, effect, oper] in &effects_of[t] {
            if delay != 0 {
                line(&mut out, &[b" (Delay ", ld(delay).as_bytes(), b" sec) "]);
            }
            if r.effect(effect as u32 as usize).is_some() && (effect as u32 as usize) < n_effects {
                let name = r.text(EE_SCREENS_SEFM_LIST_EFFECTS, effect as u32 as usize, 0);
                line(&mut out, &[b" (", &name, b") "]);
            } else {
                out.extend_from_slice(b" (BAD EFFECT) ");
            }
            operator(&mut out, oper);
        }
        out.extend_from_slice(b"\n\n");
    }

    let effects: Vec<Option<EeScenarioEffectFields>> = (0..n_effects).map(|e| r.effect(e)).collect();
    let effect_objects: Vec<Vec<[i32; 3]>> = (0..n_effects).map(|e| r.vec(EE_SCREENS_SEFM_VEC_OBJECTS, e)).collect();
    for (i, e) in effects.iter().enumerate().skip(1) {
        let Some(e) = e else { continue };
        let mut unused = e.mType != EFFECT_NONE;
        for list in effects_of.iter() {
            if !unused {
                break;
            }
            if list.iter().any(|w| w[1] as u32 as usize == i) {
                unused = false;
            }
        }
        if unused {
            let name = r.text(EE_SCREENS_SEFM_LIST_EFFECTS, i, 0);
            line(&mut out, &[b"Effect: (", &name, b") is not used in any trigger\n"]);
        }
    }

    let conditions: Vec<Option<EeScenarioConditionFields>> = (0..n_conditions).map(|c| r.condition(c)).collect();
    let used_condition = |c: usize| conditions_of.iter().any(|l| l.iter().any(|w| w[1] as u32 as usize == c));
    for (i, c) in conditions.iter().enumerate().skip(1) {
        let Some(c) = c else { continue };
        let unused = c.mType >= CONDITION_PLAYER_ATTRIBUTE && !used_condition(i);
        if unused {
            let name = r.text(EE_SCREENS_SEFM_LIST_CONDITIONS, i, 0);
            line(&mut out, &[b"Condition: (", &name, b") is not used in any trigger\n"]);
        }
    }

    let objects: Vec<Option<EeScenarioObjectFields>> = (0..n_objects).map(|o| r.object(o)).collect();
    for i in 1..n_objects {
        if objects[i].is_none() {
            continue;
        }
        let iv = i as u32;
        let mut unused = true;
        for (j, e) in effects.iter().enumerate().skip(1) {
            if !unused {
                break;
            }
            let Some(e) = e else { continue };
            if effect_objects[j].iter().any(|o| o[0] as u32 == iv) {
                unused = false;
            }
            if unused
                && (e.mTargetObject == iv
                    || e.mPlaceObject == iv
                    || e.mTextObject == iv
                    || e.mObject == iv
                    || e.mTaskObject == iv
                    || e.mLocationObject == iv)
            {
                unused = false;
            }
        }
        for (j, c) in conditions.iter().enumerate().skip(1) {
            if !unused {
                break;
            }
            let Some(c) = c else { continue };
            if c.mType != CONDITION_OBJECT || c.mObjectIndex != iv {
                continue;
            }
            if used_condition(j) {
                unused = false;
            }
        }
        for o in objects.iter().skip(1).flatten() {
            if !unused {
                break;
            }
            if o.mParent == iv || o.mNearObject == iv {
                unused = false;
            }
        }
        if unused {
            let name = r.text(EE_SCREENS_SEFM_LIST_OBJECTS, i, 0);
            line(&mut out, &[b"Object: (", &name, b") is not used in any condition, effect or other object\n"]);
        }
    }

    for i in 2..n_areas {
        let iv = i as u32;
        let mut unused = !effects
            .iter()
            .skip(1)
            .flatten()
            .any(|e| e.mTargetArea == iv || e.mPlaceArea == iv || e.mTaskArea == iv || e.mLocationArea == iv);
        if unused && objects.iter().skip(1).flatten().any(|o| o.mArea == iv) {
            unused = false;
        }
        if unused {
            let name = r.text(EE_SCREENS_SEFM_LIST_AREAS, i, 0);
            line(&mut out, &[b"Area: (", &name, b") is not used in any condition, effect or Object\n"]);
        }
    }

    for (t, effects_of_t) in effects_of.iter().enumerate() {
        let Some(fields) = r.trigger(t) else { continue };
        if !fields.mIsLooping {
            continue;
        }
        for w in effects_of_t {
            let k = w[1] as u32 as usize;
            // a missing effect is listed as BAD EFFECT above
            let Some(e) = effects.get(k).copied().flatten() else { continue };
            if (e.mType == EFFECT_OBJECT
                && (e.mObjectAction == OBJECT_ACTION_CLASS_NAME || e.mObjectAction == OBJECT_ACTION_CLASS_ATTRIBUTE))
                || (e.mType == EFFECT_PLAYER && e.mPlayerAction == PLAYER_ACTION_MODIFY_TECH_TREE)
            {
                let tn = r.text(EE_SCREENS_SEFM_LIST_TRIGGERS, t, 0);
                let en = r.text(EE_SCREENS_SEFM_LIST_EFFECTS, k, 0);
                line(
                    &mut out,
                    &[
                        b"WARNING: Potential performance issue with looping Trigger (",
                        &tn,
                        b") calling effect (",
                        &en,
                        b") which repeatedly sets the objects name, class attribute or player tech\n",
                    ],
                );
            }
        }
    }
    out
}

/// The constructor's sequence over the form's statements `x`; `make` makes, stores and builds the object.
pub fn construct(x: &mut crate::screens::editor_sepl::Sepx, shell: usize, make: impl FnOnce()) {
    use crate::screens::editor_sefmx::*;
    x(EE_SCREENS_SEFMX_SET_RECTANGLE, [0, shell, 0], &mut [0; 4], &mut [0.0, 0.0, 1023.0, 767.0]);
    make();
    x(EE_SCREENS_SEFMX_CIVILIZATION_POINTS, [0, shell, 0], &mut [0; 4], &mut [0.0; 4]);
    x(EE_SCREENS_SEFMX_STRING, [0, shell, 0], &mut [EE_SCREENS_SEFM_IDS_SE_MAP_NONE as i32, 0, 0, 0], &mut [0.0; 4]);
    x(EE_SCREENS_SEFMX_MUSIC_TEXT, [0, shell, 0], &mut [0; 4], &mut [0.0; 4]);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod construct_tests {
    use super::*;
    use crate::screens::editor_sefmx::*;

    #[test]
    fn the_constructor_sets_the_rectangle_makes_then_names_the_music() {
        let mut log: Vec<(u32, [i32; 4], [f32; 4])> = Vec::new();
        let mut made = false;
        let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]| {
            assert_eq!(p[1], 9);
            log.push((op, *i, *f));
            0
        };
        construct(&mut x, 9, || made = true);
        assert!(made);
        let ops: Vec<u32> = log.iter().map(|l| l.0).collect();
        assert_eq!(
            ops,
            [
                EE_SCREENS_SEFMX_SET_RECTANGLE,
                EE_SCREENS_SEFMX_CIVILIZATION_POINTS,
                EE_SCREENS_SEFMX_STRING,
                EE_SCREENS_SEFMX_MUSIC_TEXT
            ]
        );
        assert_eq!(log[0].2, [0.0, 0.0, 1023.0, 767.0]);
        assert_eq!(log[2].1[0], EE_SCREENS_SEFM_IDS_SE_MAP_NONE as i32);
    }
}
