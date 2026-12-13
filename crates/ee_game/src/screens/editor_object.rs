//! The scenario editor's trigger object screen (`EESETSObject`). The shared model owns the mode,
//! fields, unit list, and map selection gesture.
//! Store and load translate between the UI and the scenario
//! entry, including generated names and the selected unit IDs.
//!
//! Selection callbacks may re-enter the screen. Release the model lock before calling the host.

pub mod selection;
use crate::screens::editor_form::SharedEditorModel;
use crate::screens::editor_players::*;
use selection::{Gesture, Pointer};

// ---- the object screen's host ops (`ee_screenscpp_seob`)

/// The class list: the scenario-selectable unit classes (no projectile or missile) after class 0, sorted by name
/// (the original's `std::sort` and comparator), into the borrowed type list -> their count.
pub const EE_SCREENS_SEOB_OP_UNIT_TYPES: u32 = 104;
/// The scenario objects' list: i0 the operation (`EE_SCREENS_SEOB_SM_*`) on the entry i1.
pub const EE_SCREENS_SEOB_OP_SM: u32 = 107;
/// The editor's unit selection cleared.
pub const EE_SCREENS_SEOB_OP_CLEAR_SELECTION: u32 = 108;
/// -> the player tab's player count.
pub const EE_SCREENS_SEOB_OP_PLAYER_COUNT: u32 = 109;
/// The trigger screen's description hidden and its alphabetical sort shown.
pub const EE_SCREENS_SEOB_OP_TRIGGER_TEXT: u32 = 110;
/// The scenario object i0 (1 from the first): its field i1 (`EE_SCREENS_SEOB_F_*`) -> / set to i2.
pub const EE_SCREENS_SEOB_OP_OBJ_GET: u32 = 114;
pub const EE_SCREENS_SEOB_OP_OBJ_SET: u32 = 115;
/// The scenario object i0 named from the trigger screen's name / -> whether it exists.
pub const EE_SCREENS_SEOB_OP_OBJ_NAME_FROM_SCREEN: u32 = 116;
pub const EE_SCREENS_SEOB_OP_OBJ_EXISTS: u32 = 118;
/// The trigger screen's name box set to the scenario object i0's name.
pub const EE_SCREENS_SEOB_OP_NAME_TO_EDIT: u32 = 119;
/// -> the editor's selected unit i0's id / the number of selected units.
pub const EE_SCREENS_SEOB_OP_SELECTED_UNIT_ID: u32 = 124;
pub const EE_SCREENS_SEOB_OP_SELECTED_COUNT: u32 = 125;
/// A text (`EE_SCREENS_SEOB_TEXT_*` i0 with i1) into the output slice -> its length
/// (the whole length even when longer than the buffer; -1 for none).
pub const EE_SCREENS_SEOB_OP_TEXT: u32 = 126;
/// The scenario object i0 named from the input slice (`SetName`), the trigger screen's name box set to it.
pub const EE_SCREENS_SEOB_OP_OBJ_SET_NAME: u32 = 127;
/// The scenario list operations: sort, move down, move up, delete, duplicate, new.
pub const EE_SCREENS_SEOB_SM_SORT: i32 = 0;
pub const EE_SCREENS_SEOB_SM_DOWN: i32 = 1;
pub const EE_SCREENS_SEOB_SM_UP: i32 = 2;
pub const EE_SCREENS_SEOB_SM_DELETE: i32 = 3;
pub const EE_SCREENS_SEOB_SM_DUPLICATE: i32 = 4;
pub const EE_SCREENS_SEOB_SM_NEW: i32 = 5;

/// The texts: the scenario object i1's name (by its own index, not from the selection), the editor's selected
/// unit i1's class name, the resource string i1.
pub const EE_SCREENS_SEOB_TEXT_OBJECT_NAME: i32 = 0;
pub const EE_SCREENS_SEOB_TEXT_UNIT_CLASS: i32 = 1;
pub const EE_SCREENS_SEOB_TEXT_STRING: i32 = 2;

/// The scenario object's fields (`EESMObject`): owner, family, class, min and max counts, area, near mode, near
/// object, parent (`SetParent`), attribute, its min and max, visible by, state, selected by; the six checks (in
/// area, near, has attribute, visible by, has state, selected by); select on map, dynamic, attribute percent.
pub const EE_SCREENS_SEOB_F_OWNER: i32 = 0;
pub const EE_SCREENS_SEOB_F_FAMILY: i32 = 1;
pub const EE_SCREENS_SEOB_F_CLASS: i32 = 2;
pub const EE_SCREENS_SEOB_F_MIN: i32 = 3;
pub const EE_SCREENS_SEOB_F_MAX: i32 = 4;
pub const EE_SCREENS_SEOB_F_AREA: i32 = 5;
pub const EE_SCREENS_SEOB_F_NEAR_MODE: i32 = 6;
pub const EE_SCREENS_SEOB_F_NEAR_OBJECT: i32 = 7;
pub const EE_SCREENS_SEOB_F_PARENT: i32 = 8;
pub const EE_SCREENS_SEOB_F_ATTRIBUTE: i32 = 9;
pub const EE_SCREENS_SEOB_F_ATTRIBUTE_MIN: i32 = 10;
pub const EE_SCREENS_SEOB_F_ATTRIBUTE_MAX: i32 = 11;
pub const EE_SCREENS_SEOB_F_VISIBLE_BY: i32 = 12;
pub const EE_SCREENS_SEOB_F_STATE: i32 = 13;
pub const EE_SCREENS_SEOB_F_SELECTED_BY: i32 = 14;
pub const EE_SCREENS_SEOB_F_IN_AREA_CHECK: i32 = 15;
pub const EE_SCREENS_SEOB_F_NEAR_CHECK: i32 = 16;
pub const EE_SCREENS_SEOB_F_HAS_ATTRIBUTE_CHECK: i32 = 17;
pub const EE_SCREENS_SEOB_F_VISIBLE_BY_CHECK: i32 = 18;
pub const EE_SCREENS_SEOB_F_HAS_STATE_CHECK: i32 = 19;
pub const EE_SCREENS_SEOB_F_SELECTED_BY_CHECK: i32 = 20;
pub const EE_SCREENS_SEOB_F_SELECT_ON_MAP: i32 = 21;
pub const EE_SCREENS_SEOB_F_DYNAMIC: i32 = 22;
pub const EE_SCREENS_SEOB_F_PERCENT: i32 = 23;

// ---- the language's strings (`ee/EEStringIDs.h`; the host `static_assert`s them)

pub const EE_SCREENS_SEOB_IDS_ANY_CLASS: u32 = 13000;
pub const EE_SCREENS_SEOB_IDS_NONE: u32 = 13001;
pub const EE_SCREENS_SEOB_IDS_SE_UNIT_GROUP_UNITS: u32 = 20531;
pub const EE_SCREENS_SEOB_IDS_FAMILY: u32 = 20538;
/// Select On Map, Object Specification, Owner, Class, -, Min, Max, Dynamic, In Area, Visible By, Has State,
/// Selected By, Has Attribute: 30308..30320.
pub const EE_SCREENS_SEOB_IDS_SELECT_ON_MAP: u32 = 30308;
pub const EE_SCREENS_SEOB_IDS_UNIT_SELECTED_LIST: u32 = 30322;
pub const EE_SCREENS_SEOB_IDS_TRIGGER_EDITOR_USE_OBJECT: u32 = 30375;
pub const EE_SCREENS_SEOB_IDS_TRIGGER_PROXIMITY_FIRST: u32 = 29001;
pub const EE_SCREENS_SEOB_IDS_TRIGGER_ATTRIBUTE_FIRST: u32 = 29100;

pub(crate) const IDS_OWNER: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 2;
pub(crate) const IDS_CLASS: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 3;
pub(crate) const IDS_MIN: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 5;
pub(crate) const IDS_MAX: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 6;
pub(crate) const IDS_DYNAMIC: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 7;
const IDS_IN_AREA: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 8;
const IDS_VISIBLE_BY: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 9;
const IDS_HAS_STATE: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 10;
const IDS_SELECTED_BY: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 11;
const IDS_HAS_ATTRIBUTE: u32 = EE_SCREENS_SEOB_IDS_SELECT_ON_MAP + 12;

/// The unit groups listed before the unit sets in the family combo box.
pub const EE_SCREENS_SEOB_FAMILIES: u32 = 0x75;

/// The unit actions the state combo box lists (those with a name), in id order.
pub const EE_SCREENS_SEOB_ACTIONS: [i32; 24] = [
    1000, 1002, 1003, 1006, 1008, 1009, 1012, 1013, 1017, 2001, 2004, 2011, 2017, 2021, 4002, 4004, 4012, 4026, 5000,
    6001, 6002, 10003, 15000, 15001,
];

/// The control ids (`kSETSObject*`; the ones the check boxes are told apart by).
pub const EE_SCREENS_SEOB_AREA_CHECK: u32 = 0x846;
pub const EE_SCREENS_SEOB_NEAR_CHECK: u32 = 0x848;
pub const EE_SCREENS_SEOB_ATTRIBUTE_CHECK: u32 = 0x84a;
pub const EE_SCREENS_SEOB_VISIBLE_BY_CHECK: u32 = 0x84e;
pub const EE_SCREENS_SEOB_HAS_STATE_CHECK: u32 = 0x850;
pub const EE_SCREENS_SEOB_SELECTED_BY_CHECK: u32 = 0x852;
pub const EE_SCREENS_SEOB_SELECT_UNITS: u32 = 0x855;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectMode {
    #[default]
    Map,
    Specification,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterState {
    #[default]
    Off,
    On,
    Negated,
}

impl FilterState {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Negated,
            Self::Negated => Self::Off,
        }
    }

    fn from_field(value: i32) -> Self {
        match value {
            1 => Self::On,
            2 => Self::Negated,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectFilter {
    Area,
    Near,
    Attribute,
    VisibleBy,
    HasState,
    SelectedBy,
}

impl ObjectFilter {
    pub const ALL: [Self; 6] =
        [Self::Area, Self::Near, Self::Attribute, Self::VisibleBy, Self::HasState, Self::SelectedBy];

    pub fn id(self) -> u32 {
        match self {
            Self::Area => EE_SCREENS_SEOB_AREA_CHECK,
            Self::Near => EE_SCREENS_SEOB_NEAR_CHECK,
            Self::Attribute => EE_SCREENS_SEOB_ATTRIBUTE_CHECK,
            Self::VisibleBy => EE_SCREENS_SEOB_VISIBLE_BY_CHECK,
            Self::HasState => EE_SCREENS_SEOB_HAS_STATE_CHECK,
            Self::SelectedBy => EE_SCREENS_SEOB_SELECTED_BY_CHECK,
        }
    }

    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|filter| filter.id() == id)
    }

    pub fn label(self) -> Option<u32> {
        Some(match self {
            Self::Area => IDS_IN_AREA,
            Self::Near => return None,
            Self::Attribute => IDS_HAS_ATTRIBUTE,
            Self::VisibleBy => IDS_VISIBLE_BY,
            Self::HasState => IDS_HAS_STATE,
            Self::SelectedBy => IDS_SELECTED_BY,
        })
    }

    fn field(self) -> i32 {
        match self {
            Self::Area => EE_SCREENS_SEOB_F_IN_AREA_CHECK,
            Self::Near => EE_SCREENS_SEOB_F_NEAR_CHECK,
            Self::Attribute => EE_SCREENS_SEOB_F_HAS_ATTRIBUTE_CHECK,
            Self::VisibleBy => EE_SCREENS_SEOB_F_VISIBLE_BY_CHECK,
            Self::HasState => EE_SCREENS_SEOB_F_HAS_STATE_CHECK,
            Self::SelectedBy => EE_SCREENS_SEOB_F_SELECTED_BY_CHECK,
        }
    }
}

/// Both count and attribute ranges use five-digit numeric edits. Keep the empty state until store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectFields {
    pub font_height: u32,
    /// The scenario remembers these IDs even if the displayed list is cleared while switching modes.
    pub unit_ids: std::sync::Arc<[u32]>,
    pub unit_labels: std::sync::Arc<[String]>,
    pub unit_line: Option<usize>,
    pub families: ObjectTypes,
    pub classes: ObjectTypes,
    pub area_names: std::sync::Arc<[String]>,
    pub object_names: std::sync::Arc<[String]>,
    pub references: [Option<u32>; 3],
    pub player_count: u32,
    pub player_lines: [Option<u32>; 3],
    pub filters: [FilterState; 6],
    pub proximity: u32,
    pub attribute: u32,
    pub state_line: Option<u32>,
    pub counts: ObjectRange,
    pub attributes: ObjectRange,
    pub dynamic: bool,
    pub percent: bool,
}

/// Preserve the original bytes for generated scenario names. The stored IDs differ
/// from row numbers for visible unit sets and alphabetically sorted unit classes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectTypes {
    entries: std::sync::Arc<[(u32, Vec<u8>)]>,
    pub line: usize,
}

impl ObjectTypes {
    pub fn labels(&self) -> Vec<String> {
        self.entries.iter().map(|(_, label)| String::from_utf8_lossy(label).into_owned()).collect()
    }

    fn load(&mut self, id: u32) {
        self.line = self.entries.iter().position(|(value, _)| *value == id).unwrap_or_default();
    }

    fn id(&self) -> u32 {
        self.entries.get(self.line).map_or(0, |(id, _)| *id)
    }

    fn name(&self) -> Option<Vec<u8>> {
        if self.line == 0 {
            None
        } else {
            self.entries.get(self.line).map(|(_, label)| label.clone())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectCategory {
    Family,
    Class,
}

impl ObjectCategory {
    pub fn select(self, fields: &mut ObjectFields, line: usize) {
        let list = match self {
            Self::Family => &mut fields.families,
            Self::Class => &mut fields.classes,
        };
        if line < list.entries.len() {
            list.line = line;
        }
    }
}

pub trait ObjectHost: SeplHost {
    fn store_units(&mut self, entry: u32, ids: &[u32]);
    fn restore_units(&mut self, entry: u32);
    fn pointer(&self) -> Pointer;
    fn gesture(&mut self, gesture: Gesture);

    fn unit_sets(&mut self) -> Vec<(u32, Vec<u8>)>;
    fn class_name(&mut self, id: u32) -> Vec<u8>;
    fn scenario_names(&mut self, kind: u32) -> Vec<String>;
}

/// The parent and proximity lists share the scenario's object names, including built-ins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectReference {
    Area,
    Near,
    Parent,
}

impl ObjectReference {
    pub fn from_id(id: u32) -> Option<Self> {
        match id {
            0x847 => Some(Self::Area),
            0x854 => Some(Self::Near),
            0x859 => Some(Self::Parent),
            _ => None,
        }
    }

    pub fn names(self, fields: &ObjectFields) -> &[String] {
        if self == Self::Area {
            &fields.area_names
        } else {
            &fields.object_names
        }
    }

    pub fn select(self, fields: &mut ObjectFields, line: u32) {
        if (line as usize) < self.names(fields).len() {
            fields.references[self as usize] = Some(line);
        }
    }

    fn load(self, fields: &mut ObjectFields, line: u32) {
        let len = self.names(fields).len();
        fields.references[self as usize] = match len {
            0 => None,
            _ if (line as usize) < len => Some(line),
            _ => Some(0),
        };
    }
}

impl ObjectFields {
    pub fn cycle(&mut self, filter: ObjectFilter) {
        let state = &mut self.filters[filter as usize];
        *state = state.next();
    }
}

/// Each list has a different set of player categories before the numbered players.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectPlayer {
    Owner,
    VisibleBy,
    SelectedBy,
}

impl ObjectPlayer {
    pub fn from_id(id: u32) -> Option<Self> {
        match id {
            0x841 => Some(Self::Owner),
            0x84f => Some(Self::VisibleBy),
            0x853 => Some(Self::SelectedBy),
            _ => None,
        }
    }

    pub(crate) fn list(self, fields: &ObjectFields) -> crate::screens::editor_players::PlayerList {
        let flags = match self {
            Self::Owner => 0xe7,
            Self::VisibleBy => 0xc6,
            Self::SelectedBy => 0x82,
        };
        crate::screens::editor_players::PlayerList { flags, count: fields.player_count }
    }

    pub fn select(self, fields: &mut ObjectFields, line: u32) {
        if line < self.list(fields).len() {
            fields.player_lines[self as usize] = Some(line);
        }
    }

    fn load(self, fields: &mut ObjectFields, player: i32) {
        self.select(fields, self.list(fields).line_of(player as u32));
    }

    fn store(self, fields: &ObjectFields) -> i32 {
        self.list(fields).player_of(fields.player_lines[self as usize].unwrap_or(NONE)) as i32
    }
}

/// The fixed lists use localized string table entries or the simulation action names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectChoice {
    Proximity,
    Attribute,
    State,
}

fn action_name(id: i32) -> &'static [u8] {
    let name = ee_sim::units::script::action_name(id as u32);
    name.strip_suffix(&[0]).unwrap_or(name)
}

impl ObjectChoice {
    pub fn from_id(id: u32) -> Option<Self> {
        match id {
            0x849 => Some(Self::Proximity),
            0x84b => Some(Self::Attribute),
            0x851 => Some(Self::State),
            _ => None,
        }
    }

    fn count(self) -> u32 {
        match self {
            Self::Proximity => 3,
            Self::Attribute => 75,
            Self::State => EE_SCREENS_SEOB_ACTIONS.len() as u32,
        }
    }

    pub fn labels(self, mut localized: impl FnMut(u32) -> String) -> Vec<String> {
        (0..self.count())
            .map(|n| match self {
                Self::Proximity => localized(EE_SCREENS_SEOB_IDS_TRIGGER_PROXIMITY_FIRST + n),
                Self::Attribute => localized(EE_SCREENS_SEOB_IDS_TRIGGER_ATTRIBUTE_FIRST + n),
                Self::State => String::from_utf8_lossy(action_name(EE_SCREENS_SEOB_ACTIONS[n as usize])).into_owned(),
            })
            .collect()
    }

    /// SetCurrentSelection ignores invalid rows, retaining the previous line.
    pub fn select(self, fields: &mut ObjectFields, line: u32) {
        if line < self.count() {
            match self {
                Self::Proximity => fields.proximity = line,
                Self::Attribute => fields.attribute = line,
                Self::State => fields.state_line = Some(line),
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectRange {
    pub min: std::sync::Arc<str>,
    pub max: std::sync::Arc<str>,
}

impl ObjectRange {
    fn new(min: i32, max: i32) -> Self {
        Self { min: numeric_edit(&(min as u32).to_string()), max: numeric_edit(&(max as u32).to_string()) }
    }

    fn store(&mut self) -> (i32, i32) {
        let min = self.min.parse().unwrap_or(0);
        let max = self.max.parse().unwrap_or(0);
        if max < min {
            self.max = self.min.clone();
        }
        (min, max.max(min))
    }
}

pub fn numeric_edit(text: &str) -> std::sync::Arc<str> {
    text.chars().take(5).filter(char::is_ascii_digit).collect::<String>().into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectNumber {
    Minimum,
    Maximum,
    AttributeMin,
    AttributeMax,
}

impl ObjectNumber {
    pub fn edit(self, fields: &mut ObjectFields, text: &str) {
        let field = match self {
            Self::Minimum => &mut fields.counts.min,
            Self::Maximum => &mut fields.counts.max,
            Self::AttributeMin => &mut fields.attributes.min,
            Self::AttributeMax => &mut fields.attributes.max,
        };
        *field = numeric_edit(text);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectFlag {
    Dynamic,
    Percent,
}

impl ObjectFlag {
    pub fn set(self, fields: &mut ObjectFields, value: bool) {
        match self {
            Self::Dynamic => fields.dynamic = value,
            Self::Percent => fields.percent = value,
        }
    }
}

/// The object screen (`EESETSObject`).
#[derive(Debug, Default)]
pub struct Object {
    model: SharedEditorModel,
}

/// A text from the host (`EE_SCREENS_SEOB_OP_TEXT`); `None` for none.
fn text<H: SeplHost + ?Sized>(h: &mut H, kind: i32, arg: i32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 256];
    loop {
        let mut i = [kind, arg, buf.len() as i32, 0];
        let mut request = super::editor_trigx::Statement { output: &mut buf, ..Default::default() };
        let n = h.trigger(EE_SCREENS_SEOB_OP_TEXT, &mut request, &mut i, &mut [0.0; 4]);
        if n < 0 {
            return None;
        }
        if (n as usize) <= buf.len() {
            buf.truncate(n as usize);
            return Some(buf);
        }
        buf = vec![0u8; n as usize];
    }
}

fn obj_get<H: SeplHost + ?Sized>(h: &mut H, entry: u32, field: i32) -> i32 {
    call(h, EE_SCREENS_SEOB_OP_OBJ_GET, [0; 3], [entry as i32, field, 0, 0])
}

fn obj_set<H: SeplHost + ?Sized>(h: &mut H, entry: u32, field: i32, value: i32) {
    call(h, EE_SCREENS_SEOB_OP_OBJ_SET, [0; 3], [entry as i32, field, value, 0]);
}

impl Object {
    /// Create the map selection tool, preserving the original control indices for later panels.
    pub(crate) fn new<H: ObjectHost + ?Sized>(
        h: &mut H,
        index: &mut u32,
        model: SharedEditorModel,
        font_height: f32,
    ) -> Object {
        let o = Object { model };
        let view = h.pointer().view;
        o.model.lock().object_selection = selection::Selection::new(*index, view);
        use crate::screens::editor_selt::{c_format, EeScreensSeltArg};
        use crate::screens::editor_seplx::{EE_SCREENS_SEPX_IDS_SET, EE_SCREENS_SEPX_IDS_UNIT_FAMILY_FIRST};
        let mut families: Vec<_> = (0..EE_SCREENS_SEOB_FAMILIES)
            .map(|id| {
                let resource = EE_SCREENS_SEPX_IDS_UNIT_FAMILY_FIRST as i32 + id as i32;
                (id, text(h, EE_SCREENS_SEOB_TEXT_STRING, resource).unwrap_or_default())
            })
            .collect();
        let format = text(h, EE_SCREENS_SEOB_TEXT_STRING, EE_SCREENS_SEPX_IDS_SET as i32).unwrap_or_default();
        for (id, name) in h.unit_sets() {
            let label = c_format(&format, &[EeScreensSeltArg::Text(&name)]);
            families.push((EE_SCREENS_SEOB_FAMILIES + id, label));
        }
        {
            let mut model = o.model.lock();
            model.object_fields.families.entries = families.into();
            model.object_fields.font_height = font_height as u32;
        }
        *index += 37;
        o.set_mode(ObjectMode::Map);
        o
    }

    pub fn destroy<H: ObjectHost + ?Sized>(&self, h: &mut H) {
        self.cancel_selection(h);
    }

    pub(crate) fn cancel_selection<H: ObjectHost + ?Sized>(&self, h: &mut H) {
        let active = self.model.lock().object_selection.cancel();
        if active {
            h.gesture(Gesture::Cancel);
        }
    }

    pub fn clear_unit_ids(&self) {
        self.model.lock().object_fields.unit_ids = Default::default();
    }

    pub fn clear_unit_list(&self) {
        let mut m = self.model.lock();
        m.object_fields.unit_labels = Default::default();
        m.object_fields.unit_line = None;
    }

    /// `Deactivate`: the editor's selection cleared.
    pub fn deactivate<H: ObjectHost + ?Sized>(&self, h: &mut H) {
        self.cancel_selection(h);
        call(h, EE_SCREENS_SEOB_OP_CLEAR_SELECTION, [0; 3], [0; 4]);
    }

    /// The scenario objects' list operations (`Sort`, `MoveDown`, `MoveUp`, `Delete` (the editor's selection
    /// cleared first), `Duplicate`, `New`) on the screen's entry `selection`.
    pub fn list_op<H: SeplHost + ?Sized>(&self, h: &mut H, op: i32, selection: u32) {
        if op == EE_SCREENS_SEOB_SM_DELETE {
            call(h, EE_SCREENS_SEOB_OP_CLEAR_SELECTION, [0; 3], [0; 4]);
        }
        call(h, EE_SCREENS_SEOB_OP_SM, [0; 3], [op, selection.wrapping_add(1) as i32, 0, 0]);
    }

    /// Activate the player and area lists, populate unit classes once, and clear the action selection.
    pub fn activate<H: ObjectHost + ?Sized>(&self, h: &mut H) {
        let players = call(h, EE_SCREENS_SEOB_OP_PLAYER_COUNT, [0; 3], [0; 4]);
        call(h, EE_SCREENS_SEOB_OP_TRIGGER_TEXT, [0; 3], [0; 4]);
        {
            let mut model = self.model.lock();
            model.object_fields.player_count = players.max(0) as u32;
            model.object_fields.player_lines = [None; 3];
        }
        let areas = h.scenario_names(ee_sim::scenario::lists::EE_SCENARIO_NAMES_AREAS);
        {
            let mut model = self.model.lock();
            model.object_fields.area_names = areas.into();
            model.object_fields.references[ObjectReference::Area as usize] = None;
        }
        if self.model.lock().object_fields.classes.entries.is_empty() {
            let cap = 4096usize;
            let mut types = vec![0u32; cap];
            let mut request = super::editor_trigx::Statement { types: &mut types, ..Default::default() };
            let n = h.trigger(EE_SCREENS_SEOB_OP_UNIT_TYPES, &mut request, &mut [cap as i32, 0, 0, 0], &mut [0.0; 4]);
            types.truncate((n.max(0) as usize).min(cap));
            let classes: Vec<_> = types.into_iter().map(|id| (id, h.class_name(id))).collect();
            self.model.lock().object_fields.classes.entries = classes.into();
        }
        self.model.lock().object_fields.state_line = None;
    }

    /// `Store`: the controls written into the scenario object of the entry `selection`: its name (the trigger
    /// screen's), the mode, the picked units, the counts (the larger kept no smaller than the other), dynamic, the
    /// owner, family (a unit set by its manager's index), class, parent, the filters and their values.
    pub fn store<H: ObjectHost + ?Sized>(&self, h: &mut H, selection: u32) {
        let e = selection.wrapping_add(1);
        call(h, EE_SCREENS_SEOB_OP_OBJ_NAME_FROM_SCREEN, [0; 3], [e as i32, 0, 0, 0]);
        let v = self.is_select_on_map() as i32;
        obj_set(h, e, EE_SCREENS_SEOB_F_SELECT_ON_MAP, v);
        let ids = self.model.lock().object_fields.unit_ids.clone();
        h.store_units(e, &ids);
        let (min, max) = self.model.lock().object_fields.counts.store();
        obj_set(h, e, EE_SCREENS_SEOB_F_MIN, min);
        obj_set(h, e, EE_SCREENS_SEOB_F_MAX, max);
        let dynamic = self.model.lock().object_fields.dynamic;
        obj_set(h, e, EE_SCREENS_SEOB_F_DYNAMIC, dynamic as i32);
        let v = ObjectPlayer::Owner.store(&self.model.lock().object_fields);
        obj_set(h, e, EE_SCREENS_SEOB_F_OWNER, v);
        let (family, class) = {
            let m = self.model.lock();
            (m.object_fields.families.id(), m.object_fields.classes.id())
        };
        obj_set(h, e, EE_SCREENS_SEOB_F_FAMILY, family as i32);
        obj_set(h, e, EE_SCREENS_SEOB_F_CLASS, class as i32);
        let v = self.model.lock().object_fields.references[ObjectReference::Parent as usize].unwrap_or(NONE);
        obj_set(h, e, EE_SCREENS_SEOB_F_PARENT, v as i32);
        let filters = self.model.lock().object_fields.filters;
        for filter in ObjectFilter::ALL {
            obj_set(h, e, filter.field(), filters[filter as usize] as i32);
        }
        let area = self.model.lock().object_fields.references[ObjectReference::Area as usize].unwrap_or(NONE);
        if area != NONE {
            obj_set(h, e, EE_SCREENS_SEOB_F_AREA, area as i32);
        } else {
            obj_set(h, e, EE_SCREENS_SEOB_F_IN_AREA_CHECK, 0);
        }
        let v = self.model.lock().object_fields.proximity;
        obj_set(h, e, EE_SCREENS_SEOB_F_NEAR_MODE, v as i32);
        let near = self.model.lock().object_fields.references[ObjectReference::Near as usize].unwrap_or(NONE);
        if near != NONE {
            obj_set(h, e, EE_SCREENS_SEOB_F_NEAR_OBJECT, near as i32);
        } else {
            obj_set(h, e, EE_SCREENS_SEOB_F_NEAR_CHECK, 0);
        }
        let v = self.model.lock().object_fields.attribute;
        obj_set(h, e, EE_SCREENS_SEOB_F_ATTRIBUTE, v as i32);
        let (min, max) = self.model.lock().object_fields.attributes.store();
        obj_set(h, e, EE_SCREENS_SEOB_F_ATTRIBUTE_MIN, min);
        obj_set(h, e, EE_SCREENS_SEOB_F_ATTRIBUTE_MAX, max);
        let percent = self.model.lock().object_fields.percent;
        obj_set(h, e, EE_SCREENS_SEOB_F_PERCENT, percent as i32);
        let v = ObjectPlayer::VisibleBy.store(&self.model.lock().object_fields);
        obj_set(h, e, EE_SCREENS_SEOB_F_VISIBLE_BY, v);
        let state = self.model.lock().object_fields.state_line;
        let v = state.map_or(0, |line| EE_SCREENS_SEOB_ACTIONS[line as usize]);
        obj_set(h, e, EE_SCREENS_SEOB_F_STATE, v);
        let v = ObjectPlayer::SelectedBy.store(&self.model.lock().object_fields);
        obj_set(h, e, EE_SCREENS_SEOB_F_SELECTED_BY, v);
    }

    /// `Load`: the object lists, then the controls from the scenario object of the entry `selection` (a value past
    /// its list selects the first line), the picked units selected in the editor, the name regenerated.
    pub fn load<H: ObjectHost + ?Sized>(&self, h: &mut H, selection: u32, mode_changed: impl FnOnce(ObjectMode)) {
        let e = selection.wrapping_add(1);
        self.cancel_selection(h);
        let objects = h.scenario_names(ee_sim::scenario::lists::EE_SCENARIO_NAMES_OBJECTS);
        {
            let mut model = self.model.lock();
            model.object_fields.object_names = objects.into();
            model.object_fields.references[ObjectReference::Parent as usize] = None;
            model.object_fields.references[ObjectReference::Near as usize] = None;
        }
        call(h, EE_SCREENS_SEOB_OP_NAME_TO_EDIT, [0; 3], [e as i32, 0, 0, 0]);
        let mode = if obj_get(h, e, EE_SCREENS_SEOB_F_SELECT_ON_MAP) != 0 {
            ObjectMode::Map
        } else {
            ObjectMode::Specification
        };
        // A radio change used to synchronously clear the old selection and update the generated name.
        if self.model.lock().object_mode != mode {
            mode_changed(mode);
        }
        call(h, EE_SCREENS_SEOB_OP_CLEAR_SELECTION, [0; 3], [0; 4]);
        self.clear_unit_ids();
        h.restore_units(e);
        let min = obj_get(h, e, EE_SCREENS_SEOB_F_MIN);
        let max = obj_get(h, e, EE_SCREENS_SEOB_F_MAX);
        let value = obj_get(h, e, EE_SCREENS_SEOB_F_DYNAMIC) != 0;
        {
            let mut model = self.model.lock();
            model.object_fields.counts = ObjectRange::new(min, max);
            model.object_fields.dynamic = value;
        }
        let v = obj_get(h, e, EE_SCREENS_SEOB_F_OWNER);
        ObjectPlayer::Owner.load(&mut self.model.lock().object_fields, v);
        let family = obj_get(h, e, EE_SCREENS_SEOB_F_FAMILY) as u32;
        let class = obj_get(h, e, EE_SCREENS_SEOB_F_CLASS) as u32;
        {
            let mut m = self.model.lock();
            m.object_fields.families.load(family);
            m.object_fields.classes.load(class);
        }
        for filter in ObjectFilter::ALL {
            let value = obj_get(h, e, filter.field());
            self.model.lock().object_fields.filters[filter as usize] = FilterState::from_field(value);
        }
        for (role, field) in [
            (ObjectReference::Area, EE_SCREENS_SEOB_F_AREA),
            (ObjectReference::Near, EE_SCREENS_SEOB_F_NEAR_OBJECT),
            (ObjectReference::Parent, EE_SCREENS_SEOB_F_PARENT),
        ] {
            let value = obj_get(h, e, field) as u32;
            role.load(&mut self.model.lock().object_fields, value);
        }
        let proximity = obj_get(h, e, EE_SCREENS_SEOB_F_NEAR_MODE) as u32;
        let attribute = obj_get(h, e, EE_SCREENS_SEOB_F_ATTRIBUTE) as u32;
        let min = obj_get(h, e, EE_SCREENS_SEOB_F_ATTRIBUTE_MIN);
        let max = obj_get(h, e, EE_SCREENS_SEOB_F_ATTRIBUTE_MAX);
        let value = obj_get(h, e, EE_SCREENS_SEOB_F_PERCENT) != 0;
        {
            let mut model = self.model.lock();
            ObjectChoice::Proximity.select(&mut model.object_fields, proximity);
            ObjectChoice::Attribute.select(&mut model.object_fields, attribute);
            model.object_fields.attributes = ObjectRange::new(min, max);
            model.object_fields.percent = value;
        }
        let v = obj_get(h, e, EE_SCREENS_SEOB_F_VISIBLE_BY);
        ObjectPlayer::VisibleBy.load(&mut self.model.lock().object_fields, v);
        let state = obj_get(h, e, EE_SCREENS_SEOB_F_STATE);
        let line = EE_SCREENS_SEOB_ACTIONS.iter().position(|&id| id == state).unwrap_or(0);
        self.model.lock().object_fields.state_line = Some(line as u32);
        let v = obj_get(h, e, EE_SCREENS_SEOB_F_SELECTED_BY);
        ObjectPlayer::SelectedBy.load(&mut self.model.lock().object_fields, v);
        self.update_selection(h, selection);
    }

    /// `UpdateSelection`: in the pick-on-map mode the editor's selected units listed (their ids kept); then an
    /// object named automatically (`<...>`) is renamed: from its units (the first one's class and id % 1000, "+"
    /// for more), else from its parent ("#:" and its name), its class, its family or its owner's units, "*" when
    /// dynamic.
    pub fn update_selection<H: SeplHost + ?Sized>(&self, h: &mut H, selection: u32) {
        let map = self.is_select_on_map();
        if map {
            let n = call(h, EE_SCREENS_SEOB_OP_SELECTED_COUNT, [0; 3], [0; 4]).max(0) as u32;
            let mut ids = Vec::with_capacity(n as usize);
            let mut labels = Vec::with_capacity(n as usize);
            let mut label = String::new();
            for i in 0..n {
                // A missing class resource leaves the previous name in the original's buffer.
                if let Some(name) = text(h, EE_SCREENS_SEOB_TEXT_UNIT_CLASS, i as i32) {
                    label = String::from_utf8_lossy(&name).into_owned();
                }
                labels.push(label.clone());
                ids.push(call(h, EE_SCREENS_SEOB_OP_SELECTED_UNIT_ID, [0; 3], [i as i32, 0, 0, 0]) as u32);
            }
            let mut m = self.model.lock();
            m.object_fields.unit_ids = ids.into();
            m.object_fields.unit_labels = labels.into();
            m.object_fields.unit_line = None;
        }
        let e = selection.wrapping_add(1);
        if call(h, EE_SCREENS_SEOB_OP_OBJ_EXISTS, [0; 3], [e as i32, 0, 0, 0]) == 0 {
            return;
        }
        let name = text(h, EE_SCREENS_SEOB_TEXT_OBJECT_NAME, e as i32).unwrap_or_default();
        if name.first() != Some(&b'<') {
            return;
        }
        let mut type_name: Vec<u8>;
        if self.is_select_on_map() {
            let count = call(h, EE_SCREENS_SEOB_OP_SELECTED_COUNT, [0; 3], [0; 4]) as u32;
            if count > 0 {
                type_name = text(h, EE_SCREENS_SEOB_TEXT_UNIT_CLASS, 0).unwrap_or_default();
                let id = call(h, EE_SCREENS_SEOB_OP_SELECTED_UNIT_ID, [0; 3], [0; 4]);
                type_name.extend_from_slice(format!("{}", id as u32 % 1000).as_bytes());
            } else {
                type_name = text(h, EE_SCREENS_SEOB_TEXT_STRING, EE_SCREENS_SEOB_IDS_NONE as i32).unwrap_or_default();
            }
            if count > 1 {
                type_name.push(b'+');
            }
        } else {
            let parent = self.model.lock().object_fields.references[ObjectReference::Parent as usize].unwrap_or(NONE);
            if parent == 0 {
                let selected = {
                    let m = self.model.lock();
                    m.object_fields.classes.name().or_else(|| m.object_fields.families.name())
                };
                if let Some(name) = selected {
                    type_name = name;
                } else {
                    let (list, row) = {
                        let m = self.model.lock();
                        let fields = &m.object_fields;
                        (ObjectPlayer::Owner.list(fields), fields.player_lines[ObjectPlayer::Owner as usize])
                    };
                    type_name = list.label(row.unwrap_or(NONE), |id| {
                        text(h, EE_SCREENS_SEOB_TEXT_STRING, id as i32).unwrap_or_default()
                    });
                    type_name.push(b' ');
                    let units = EE_SCREENS_SEOB_IDS_SE_UNIT_GROUP_UNITS as i32;
                    type_name.extend(text(h, EE_SCREENS_SEOB_TEXT_STRING, units).unwrap_or_default());
                }
            } else {
                type_name = b"#:".to_vec();
                type_name.extend(text(h, EE_SCREENS_SEOB_TEXT_OBJECT_NAME, parent as i32).unwrap_or_default());
            }
            if self.model.lock().object_fields.dynamic {
                type_name.push(b'*');
            }
        }
        let mut name = vec![b'<'];
        name.extend(type_name);
        name.push(b'>');
        let mut request = super::editor_trigx::Statement { input: &name, ..Default::default() };
        h.trigger(
            EE_SCREENS_SEOB_OP_OBJ_SET_NAME,
            &mut request,
            &mut [e as i32, name.len() as i32, 0, 0],
            &mut [0.0; 4],
        );
    }

    pub fn is_select_on_map(&self) -> bool {
        self.model.lock().object_mode == ObjectMode::Map
    }

    pub fn set_mode(&self, mode: ObjectMode) {
        self.model.lock().object_mode = mode;
    }

    /// The editor sends pointer samples while the map-selection page is active.
    pub fn mouse_move<H: ObjectHost + ?Sized>(&self, h: &mut H, x: f32, y: f32) {
        if !self.is_select_on_map() {
            self.cancel_selection(h);
            return;
        }
        let input = h.pointer();
        let gesture = self.model.lock().object_selection.update(ee_base::math::types::Ge2DPoint { x, y }, input);
        if let Some(gesture) = gesture {
            h.gesture(gesture);
        }
    }
}

/// `ClearUnitList`, `Deactivate`, a list operation
/// (`a`: `EE_SCREENS_SEOB_SM_*`, `b`: the selection), `Activate`, `Store(a)`, `Load(a)`, `UpdateSelection(a)`,
/// `GetIsSelectOnMap` (answered), the mode set (`a`), the picked units' ids cleared.
pub const EE_SCREENS_SEOB_CLEAR_UNIT_LIST: u32 = 5;
pub const EE_SCREENS_SEOB_DEACTIVATE: u32 = 6;
pub const EE_SCREENS_SEOB_LIST_OP: u32 = 7;
pub const EE_SCREENS_SEOB_ACTIVATE: u32 = 8;
pub const EE_SCREENS_SEOB_STORE: u32 = 9;
pub const EE_SCREENS_SEOB_LOAD: u32 = 10;
pub const EE_SCREENS_SEOB_UPDATE_SELECTION: u32 = 11;
pub const EE_SCREENS_SEOB_IS_SELECT_ON_MAP: u32 = 12;
pub const EE_SCREENS_SEOB_SET_SELECT_ON_MAP: u32 = 13;
pub const EE_SCREENS_SEOB_CLEAR_UNIT_IDS: u32 = 14;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Rec {
        class_reads: usize,
        pointer: Pointer,
        gestures: Vec<Gesture>,
        fields: HashMap<(i32, i32), i32>,
        names: HashMap<i32, Vec<u8>>,
        selected: Vec<(i32, Vec<u8>)>,
        stored: HashMap<u32, Vec<u32>>,
        log: Vec<(u32, [usize; 3], [i32; 4])>,
    }

    impl ObjectHost for Rec {
        fn store_units(&mut self, entry: u32, ids: &[u32]) {
            self.stored.insert(entry, ids.to_vec());
        }
        fn restore_units(&mut self, entry: u32) {
            if let Some(ids) = self.stored.get(&entry) {
                self.selected = ids.iter().map(|&id| (id as i32, format!("Unit {id}").into_bytes())).collect();
            }
        }

        fn pointer(&self) -> Pointer {
            self.pointer
        }
        fn gesture(&mut self, gesture: Gesture) {
            self.gestures.push(gesture);
        }

        fn unit_sets(&mut self) -> Vec<(u32, Vec<u8>)> {
            vec![(1, b"Ships".to_vec()), (3, b"Ground".to_vec())]
        }
        fn class_name(&mut self, id: u32) -> Vec<u8> {
            self.class_reads += 1;
            format!("Class{id}").into_bytes()
        }
        fn scenario_names(&mut self, kind: u32) -> Vec<String> {
            if kind == ee_sim::scenario::lists::EE_SCENARIO_NAMES_AREAS {
                vec!["Off Map".into(), "A".into()]
            } else {
                vec!["None".into(), "B".into(), "C".into()]
            }
        }
    }

    impl SeplHost for Rec {
        fn op(&mut self, op: u32, args: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
            self.trigger(op, &mut crate::screens::editor_trigx::Statement { args, ..Default::default() }, i, f)
        }

        fn trigger(
            &mut self,
            op: u32,
            call: &mut crate::screens::editor_trigx::Statement<'_>,
            i: &mut [i32; 4],
            _f: &mut [f32; 4],
        ) -> i32 {
            match op {
                EE_SCREENS_SEOB_OP_OBJ_GET => *self.fields.get(&(i[0], i[1])).unwrap_or(&0),
                EE_SCREENS_SEOB_OP_OBJ_SET => {
                    self.fields.insert((i[0], i[1]), i[2]);
                    0
                }
                EE_SCREENS_SEOB_OP_OBJ_EXISTS => self.names.contains_key(&i[0]) as i32,
                EE_SCREENS_SEOB_OP_UNIT_TYPES => {
                    call.types[..4].copy_from_slice(&[0u32, 30, 10, 20]);
                    4
                }
                EE_SCREENS_SEOB_OP_SELECTED_COUNT => self.selected.len() as i32,
                EE_SCREENS_SEOB_OP_SELECTED_UNIT_ID => self.selected[i[0] as usize].0,
                EE_SCREENS_SEOB_OP_TEXT => {
                    let t: Vec<u8> = match i[0] {
                        EE_SCREENS_SEOB_TEXT_OBJECT_NAME => match self.names.get(&i[1]) {
                            Some(n) => n.clone(),
                            None => return -1,
                        },
                        EE_SCREENS_SEOB_TEXT_UNIT_CLASS if self.selected[i[1] as usize].1.is_empty() => return -1,
                        EE_SCREENS_SEOB_TEXT_UNIT_CLASS => self.selected[i[1] as usize].1.clone(),
                        EE_SCREENS_SEOB_TEXT_STRING if i[1] == 30481 => b"Set: %s".to_vec(),
                        EE_SCREENS_SEOB_TEXT_STRING => format!("S{}", i[1]).into_bytes(),
                        _ => format!("L{}.{}", call.args[1], i[1]).into_bytes(),
                    };
                    call.write(&t)
                }
                EE_SCREENS_SEOB_OP_OBJ_SET_NAME => {
                    self.names.insert(i[0], call.input.to_vec());
                    0
                }
                _ => {
                    self.log.push((op, call.args, *i));
                    0
                }
            }
        }
    }

    fn made() -> (Rec, Object, u32) {
        let mut h = Rec::default();
        let mut index = 227;
        let o = Object::new(&mut h, &mut index, SharedEditorModel::default(), 16.0);
        (h, o, index)
    }

    #[test]
    fn the_selection_tool_preserves_control_indices_and_loads_families() {
        let (_, o, index) = made();
        assert_eq!(index, 264);
        assert!(o.is_select_on_map());
        // the family combo: the unit sets 1 and 3 listed
        let f = o.model.lock().object_fields.families.clone();
        assert_eq!(f.entries.len(), EE_SCREENS_SEOB_FAMILIES as usize + 2);
        assert_eq!(f.entries[117], (118, b"Set: Ships".to_vec()));
        assert_eq!(f.entries[118], (120, b"Set: Ground".to_vec()));
    }

    #[test]
    fn unit_list_preserves_order_and_last_found_name_and_clears_selection() {
        let (mut h, o, _) = made();
        h.selected = vec![(7, b"Pike".to_vec()), (2, vec![]), (3, b"Citizen".to_vec())];
        o.update_selection(&mut h, 0);
        assert_eq!(&*o.model.lock().object_fields.unit_labels, ["Pike", "Pike", "Citizen"]);
        assert_eq!(&*o.model.lock().object_fields.unit_ids, [7, 2, 3]);
        o.model.lock().object_fields.unit_line = Some(2);
        o.clear_unit_list();
        assert!(o.model.lock().object_fields.unit_labels.is_empty());
        assert_eq!(o.model.lock().object_fields.unit_line, None);
    }

    #[test]
    fn stored_map_units_round_trip_in_order_independently_of_the_display_list() {
        let (mut h, o, _) = made();
        h.selected = vec![(8, b"Citizen".to_vec()), (2, b"Pike".to_vec())];
        o.update_selection(&mut h, 0);
        o.clear_unit_list();
        o.store(&mut h, 0);
        assert_eq!(h.stored[&1], [8, 2]);
        o.clear_unit_ids();
        h.selected.clear();
        o.load(&mut h, 0, |mode| o.set_mode(mode));
        let restored = o.model.lock().object_fields.clone();
        assert_eq!(&*restored.unit_ids, [8, 2]);
        assert_eq!(&*restored.unit_labels, ["Unit 8", "Unit 2"]);
        o.clear_unit_ids();
        o.store(&mut h, 0);
        assert!(h.stored[&1].is_empty());
        assert_eq!(&*restored.unit_ids, [8, 2]);
    }

    #[test]
    fn every_filter_cycles_on_negated_off() {
        let mut fields = ObjectFields::default();
        for filter in ObjectFilter::ALL {
            for state in [FilterState::On, FilterState::Negated, FilterState::Off] {
                fields.cycle(filter);
                assert_eq!(fields.filters[filter as usize], state);
            }
        }
        ObjectReference::Near.load(&mut fields, 123);
        assert_eq!(fields.references[ObjectReference::Near as usize], None);
    }

    #[test]
    fn fixed_choices_round_trip_and_ignore_invalid_rows() {
        let (mut h, o, _) = made();
        h.fields.insert((2, EE_SCREENS_SEOB_F_NEAR_MODE), 2);
        h.fields.insert((2, EE_SCREENS_SEOB_F_ATTRIBUTE), 74);
        o.load(&mut h, 1, |mode| o.set_mode(mode));
        {
            let mut model = o.model.lock();
            ObjectChoice::Proximity.select(&mut model.object_fields, 3);
            ObjectChoice::Attribute.select(&mut model.object_fields, u32::MAX);
        }
        o.store(&mut h, 2);
        assert_eq!(h.fields[&(3, EE_SCREENS_SEOB_F_NEAR_MODE)], 2);
        assert_eq!(h.fields[&(3, EE_SCREENS_SEOB_F_ATTRIBUTE)], 74);
    }

    #[test]
    fn the_action_names_lose_their_nul() {
        assert_eq!(action_name(0), b"Invalid");
        assert_eq!(action_name(-7), b"");
    }

    #[test]
    fn state_choices_round_trip_every_named_action_and_default_unknown_ids_to_the_first_row() {
        let (mut h, o, _) = made();
        let labels = ObjectChoice::State.labels(|_| unreachable!());
        assert_eq!(labels.len(), 24);
        for (line, (&id, label)) in EE_SCREENS_SEOB_ACTIONS.iter().zip(&labels).enumerate() {
            assert_eq!(ee_sim::units::script::action_id(label.as_bytes()), id);
            h.fields.insert((2, EE_SCREENS_SEOB_F_STATE), id);
            o.load(&mut h, 1, |mode| o.set_mode(mode));
            assert_eq!(o.model.lock().object_fields.state_line, Some(line as u32));
            o.store(&mut h, 2);
            assert_eq!(h.fields[&(3, EE_SCREENS_SEOB_F_STATE)], id);
        }
        h.fields.insert((2, EE_SCREENS_SEOB_F_STATE), -1);
        o.load(&mut h, 1, |mode| o.set_mode(mode));
        assert_eq!(o.model.lock().object_fields.state_line, Some(0));
        o.activate(&mut h);
        assert_eq!(o.model.lock().object_fields.state_line, None);
    }

    #[test]
    fn activate_builds_the_class_list_once() {
        let (mut h, o, _) = made();
        o.activate(&mut h);
        o.activate(&mut h);
        assert_eq!(h.class_reads, 4);
        assert_eq!(o.model.lock().object_fields.classes.labels(), ["Class0", "Class30", "Class10", "Class20"]);
    }

    #[test]
    fn player_categories_and_numbered_players_round_trip_each_role() {
        let mut fields = ObjectFields { player_count: 2, ..Default::default() };
        for (role, ids) in [
            (ObjectPlayer::Owner, &[0, 1, 2, 5, 6, 7, 8][..]),
            (ObjectPlayer::VisibleBy, &[1, 2, 6, 7, 8][..]),
            (ObjectPlayer::SelectedBy, &[1, 7, 8][..]),
        ] {
            let list = role.list(&fields);
            assert_eq!(list.len() as usize, ids.len());
            for (line, &id) in ids.iter().enumerate() {
                role.load(&mut fields, id);
                assert_eq!(fields.player_lines[role as usize], Some(line as u32));
                assert_eq!(role.store(&fields), id);
            }
            assert_eq!(list.label(list.len() - 1, |_| b"Player %ld".to_vec()), b"Player 2");
        }
    }

    #[test]
    fn numeric_fields_preserve_the_five_character_limit_and_clamp_on_store() {
        let mut fields = ObjectFields::default();
        ObjectNumber::Minimum.edit(&mut fields, "12a34x");
        ObjectNumber::Maximum.edit(&mut fields, "");
        assert_eq!(&*fields.counts.min, "1234");
        assert_eq!(fields.counts.store(), (1234, 1234));
        ObjectNumber::AttributeMin.edit(&mut fields, "123456");
        ObjectNumber::AttributeMax.edit(&mut fields, "10");
        assert_eq!(fields.attributes.store(), (12345, 12345));
        assert_eq!(&*fields.attributes.max, "12345");
    }

    #[test]
    fn store_clamps_the_counts_and_maps_the_unit_sets() {
        let (mut h, o, _) = made();
        o.activate(&mut h);
        o.model.lock().object_fields.counts = ObjectRange::new(5, 3);
        o.model.lock().object_fields.attributes = ObjectRange::new(9, 12);
        ObjectCategory::Family.select(&mut o.model.lock().object_fields, EE_SCREENS_SEOB_FAMILIES as usize + 1);
        ObjectCategory::Class.select(&mut o.model.lock().object_fields, 2);
        o.model.lock().object_fields.references[ObjectReference::Parent as usize] = Some(1);
        o.model.lock().object_fields.filters[ObjectFilter::Area as usize] = FilterState::On;
        o.model.lock().object_fields.filters[ObjectFilter::Near as usize] = FilterState::Negated;
        // no area selected: the area check cleared; a near object: kept
        o.model.lock().object_fields.references[ObjectReference::Near as usize] = Some(0);
        o.store(&mut h, 4);
        let f = |h: &Rec, k| h.fields[&(5, k)];
        assert_eq!(&*o.model.lock().object_fields.counts.max, "5");
        assert_eq!((f(&h, EE_SCREENS_SEOB_F_MIN), f(&h, EE_SCREENS_SEOB_F_MAX)), (5, 5));
        assert_eq!((f(&h, EE_SCREENS_SEOB_F_ATTRIBUTE_MIN), f(&h, EE_SCREENS_SEOB_F_ATTRIBUTE_MAX)), (9, 12));
        assert_eq!(f(&h, EE_SCREENS_SEOB_F_FAMILY), 3 + EE_SCREENS_SEOB_FAMILIES as i32);
        assert_eq!(f(&h, EE_SCREENS_SEOB_F_CLASS), 10);
        assert_eq!(f(&h, EE_SCREENS_SEOB_F_PARENT), 1);
        assert_eq!(f(&h, EE_SCREENS_SEOB_F_IN_AREA_CHECK), 0);
        assert_eq!(f(&h, EE_SCREENS_SEOB_F_NEAR_CHECK), 2);
        assert_eq!(f(&h, EE_SCREENS_SEOB_F_NEAR_OBJECT), 0);
        assert_eq!(h.fields.get(&(5, EE_SCREENS_SEOB_F_AREA)), None);
        // the min count raised to the max when it is the larger one
        o.model.lock().object_fields.counts = ObjectRange::new(1, 0);
        o.store(&mut h, 4);
        assert_eq!(&*o.model.lock().object_fields.counts.max, "1");
    }

    #[test]
    fn load_selects_within_the_lists_and_maps_the_sets_back() {
        let (mut h, o, _) = made();
        o.activate(&mut h);
        h.fields.insert((2, EE_SCREENS_SEOB_F_FAMILY), 3 + EE_SCREENS_SEOB_FAMILIES as i32);
        h.fields.insert((2, EE_SCREENS_SEOB_F_CLASS), 20);
        h.fields.insert((2, EE_SCREENS_SEOB_F_AREA), 5);
        h.fields.insert((2, EE_SCREENS_SEOB_F_PARENT), 2);
        h.fields.insert((2, EE_SCREENS_SEOB_F_NEAR_OBJECT), 1);
        h.fields.insert((2, EE_SCREENS_SEOB_F_HAS_STATE_CHECK), 2);
        o.load(&mut h, 1, |mode| o.set_mode(mode));
        assert_eq!(o.model.lock().object_fields.families.line, EE_SCREENS_SEOB_FAMILIES as usize + 1);
        assert_eq!(o.model.lock().object_fields.classes.line, 3);
        assert_eq!(o.model.lock().object_fields.references, [Some(0), Some(1), Some(2)]);
        assert_eq!(o.model.lock().object_fields.filters[ObjectFilter::HasState as usize], FilterState::Negated);
        assert!(!o.is_select_on_map());
        // an unknown set: any family
        h.fields.insert((2, EE_SCREENS_SEOB_F_FAMILY), 2 + EE_SCREENS_SEOB_FAMILIES as i32);
        o.load(&mut h, 1, |_| panic!("unchanged mode must preserve selection"));
        assert_eq!(o.model.lock().object_fields.families.line, 0);
    }

    #[test]
    fn update_selection_names_an_automatic_object() {
        let (mut h, o, _) = made();
        h.names.insert(1, b"<x>".to_vec());
        h.names.insert(2, b"Mine".to_vec());
        o.set_mode(ObjectMode::Map);
        h.selected = vec![(1234, b"Citizen".to_vec()), (7, b"Clubman".to_vec())];
        o.update_selection(&mut h, 0);
        assert_eq!(h.names[&1], b"<Citizen234+>");
        assert_eq!(&*o.model.lock().object_fields.unit_ids, [1234, 7]);
        h.selected.clear();
        o.update_selection(&mut h, 0);
        assert_eq!(h.names[&1], format!("<S{}>", EE_SCREENS_SEOB_IDS_NONE).into_bytes());
        // the specification: the parent, else the class, the family, the owner's units; dynamic
        o.set_mode(ObjectMode::Specification);
        o.model.lock().object_fields.dynamic = true;
        o.model.lock().object_fields.references[ObjectReference::Parent as usize] = Some(2);
        o.update_selection(&mut h, 0);
        assert_eq!(h.names[&1], b"<#:Mine*>");
        o.model.lock().object_fields.dynamic = false;
        o.model.lock().object_fields.references[ObjectReference::Parent as usize] = Some(0);
        ObjectCategory::Class.select(&mut o.model.lock().object_fields, 0);
        ObjectCategory::Family.select(&mut o.model.lock().object_fields, 4);
        o.update_selection(&mut h, 0);
        assert_eq!(h.names[&1], b"<S31955>");
        ObjectCategory::Family.select(&mut o.model.lock().object_fields, 0);
        ObjectPlayer::Owner.select(&mut o.model.lock().object_fields, 1);
        o.update_selection(&mut h, 0);
        let want = format!("<S29051 S{}>", EE_SCREENS_SEOB_IDS_SE_UNIT_GROUP_UNITS);
        assert_eq!(h.names[&1], want.into_bytes());
        // a name of the person's own: kept
        o.update_selection(&mut h, 1);
        assert_eq!(h.names[&2], b"Mine");
    }

    #[test]
    fn the_object_screen_owns_map_gestures_only_while_selecting_on_the_map() {
        use selection::Button;
        let (mut h, o, _) = made();
        h.pointer.view.right = 200.;
        h.pointer.view.bottom = 150.;
        h.pointer.press = Some(Button::Left);
        o.set_mode(ObjectMode::Specification);
        o.mouse_move(&mut h, 30., 40.);
        assert!(h.gestures.is_empty());
        o.set_mode(ObjectMode::Map);
        o.mouse_move(&mut h, 30., 40.);
        h.pointer.press = None;
        h.pointer.held[0] = true;
        o.mouse_move(&mut h, 100., 70.);
        assert!(o.model.lock().object_selection.outline().is_some());
        o.deactivate(&mut h);
        assert_eq!(h.gestures, [Gesture::Begin, Gesture::Cancel]);
        assert!(!o.model.lock().object_selection.active());
    }

    #[test]
    fn loading_another_map_object_cancels_the_previous_press_even_when_the_mode_is_unchanged() {
        let (mut h, o, _) = made();
        h.pointer.view.right = 200.;
        h.pointer.view.bottom = 150.;
        h.pointer.press = Some(selection::Button::Right);
        o.mouse_move(&mut h, 30., 40.);
        h.fields.insert((2, EE_SCREENS_SEOB_F_SELECT_ON_MAP), 1);
        o.load(&mut h, 1, |_| panic!("mode did not change"));
        h.pointer.press = None;
        h.pointer.released[1] = true;
        o.mouse_move(&mut h, 30., 40.);
        assert_eq!(h.gestures, [Gesture::Begin, Gesture::Cancel]);
        assert!(!o.model.lock().object_selection.active());
    }

    #[test]
    fn delete_clears_the_selection_first_and_destruction_needs_no_control_callbacks() {
        let (mut h, o, _) = made();
        h.log.clear();
        o.list_op(&mut h, EE_SCREENS_SEOB_SM_DELETE, 2);
        assert_eq!(h.log[0].0, EE_SCREENS_SEOB_OP_CLEAR_SELECTION);
        assert_eq!((h.log[1].0, h.log[1].2[0], h.log[1].2[1]), (EE_SCREENS_SEOB_OP_SM, EE_SCREENS_SEOB_SM_DELETE, 3));
        h.log.clear();
        o.destroy(&mut h);
        assert!(h.log.is_empty());
    }
}
