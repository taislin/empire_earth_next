//! The main game form's unit hack whole in Rust (the original `EEUIFMGUnitHack`, `EEUIFMainGame.cpp`
//! 0x2628e5..0x262e73; no RTTI, not polymorphic): the alphabetical list of the player-placeable unit classes, the
//! object combo box it fills, the reload of a class's data and the developer placement of a unit on a Shift or Ctrl
//! click. The main game form owns the [`UnitHack`]; the world, the controls, the keyboard and the messages are the
//! form's, reached through [`UnitHackHost`] (`unit_hack_calls.rs`).
//!
//! The placement needs a mode above 0, and nothing sets the mode (the constructor's 0): the original's placement
//! returns after its tile and key reads, kept as it was.

const CATEGORY_PROJECTILE: i32 = 9;
const CATEGORY_BOMB: i32 = 0xb;
const CATEGORY_MISSILE: i32 = 0xc;
const CATEGORY_TORPEDO: i32 = 0x14;
const TYPE_PATH_POINT: i32 = 0xdf;
const TYPE_WAYPOINT: i32 = 0x104;
const TYPE_FOUNDATION_2X2: i32 = 0x132;
const TYPE_FOUNDATION_3X3: i32 = 0x133;
const TYPE_FOUNDATION_1X1: i32 = 0x136;
const TYPE_FOUNDATION_6X6: i32 = 0x168;
/// The list boxes' `GetCurrentSelection` codes: no error, and the one the player list's second read also accepts.
const LIST_OK: i32 = 0;
const LIST_ERROR_D: i32 = 0xd;

/// The form's two list boxes the hack reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HackList {
    Objects,
    Players,
}

/// The modifier keys the placement reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HackKey {
    Shift,
    Control,
}

/// What the hack needs from the game and the main game form.
pub trait UnitHackHost {
    /// The object combo box: `DeleteAllEntries`, `AppendLine`, `SetCurrentSelection(0)`, `GetCurrentSelection`
    /// (`None` for no selection).
    fn combo_clear(&mut self);
    fn combo_append(&mut self, line: &[u8]);
    fn combo_select_first(&mut self);
    fn combo_selection(&mut self) -> Option<u32>;
    /// `list->GetListBox()->GetCurrentSelection(selection)`: the call's error code (`selection` is left as it was
    /// when the box writes none).
    fn list_selection(&mut self, list: HackList, selection: &mut u32) -> i32;
    /// Whether the map has the tile at the point.
    fn has_tile(&mut self, point: [f32; 2]) -> bool;
    /// The key's value (0 when up).
    fn key(&mut self, key: HackKey) -> i32;
    /// Whether player slot `player` is empty or the local player.
    fn player_skipped(&mut self, player: i32) -> bool;
    fn local_player(&mut self) -> i32;
    /// `EEMHackANewUnit(unit_type, tile, player)` sent as local input.
    fn send_place(&mut self, unit_type: i32, player: i32, tile: [f32; 2]);
    /// `EEMLoadUnitData(class, true)` sent as local input.
    fn send_load(&mut self, class: i32);
    /// Whether the view rectangle contains the point.
    fn in_view(&mut self, point: [f32; 2]) -> bool;
    fn left_just_pressed(&mut self) -> bool;
    fn left_just_released(&mut self) -> bool;
    /// `EEPointUnitOrTile(point, ..., true)`: the point found.
    fn point_under(&mut self, point: [f32; 2]) -> Option<[f32; 2]>;
}

/// The hack's record (`mNames`, `mClassIDs`, `mMode`, `mL28`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitHack {
    pub names: Vec<Vec<u8>>,
    pub class_ids: Vec<i32>,
    pub mode: u32,
    pub l28: i32,
}

impl UnitHack {
    /// 0x2628e5: the player-placeable unit classes, enabled, not projectiles, bombs, missiles or torpedoes, not
    /// waypoints, path points or foundations, by name in byte order (a name equal to an earlier one goes after it).
    pub fn new(classes: &ee_sim::world::UnitClassTable) -> Self {
        let mut hack = UnitHack { l28: -1, ..Self::default() };
        for (id, class) in classes.iter() {
            let fields = &class.fields;
            if !fields.mIsEnabled || !fields.mIsPlayerPlaceable {
                continue;
            }
            let category = fields.mCategory as i32;
            if matches!(category, CATEGORY_PROJECTILE | CATEGORY_BOMB | CATEGORY_MISSILE | CATEGORY_TORPEDO) {
                continue;
            }
            let unit_type = fields.mUnitType as i32;
            if matches!(
                unit_type,
                TYPE_WAYPOINT
                    | TYPE_PATH_POINT
                    | TYPE_FOUNDATION_1X1
                    | TYPE_FOUNDATION_2X2
                    | TYPE_FOUNDATION_3X3
                    | TYPE_FOUNDATION_6X6
            ) {
                continue;
            }
            let name = class.name_ustring().as_bytes().to_vec();
            let at = hack.names.iter().position(|n| name < *n).unwrap_or(hack.names.len());
            hack.names.insert(at, name);
            hack.class_ids.insert(at, id.index() as i32);
        }
        hack
    }

    /// 0x262c6f: the object combo box refilled with the names, the first selected.
    pub fn fill_combo_box(&self, h: &mut (impl UnitHackHost + ?Sized)) {
        h.combo_clear();
        for name in &self.names {
            h.combo_append(name);
        }
        h.combo_select_first();
    }

    /// 0x262cdc: a reload of the data of the class selected in the object combo box.
    pub fn load_unit_data(&self, h: &mut (impl UnitHackHost + ?Sized)) {
        if let Some(selection) = h.combo_selection() {
            h.send_load(self.class_ids[selection as usize]);
        }
    }

    /// 0x262e29: the selection of the object list (mode 1) or the player list (mode 2), else 0.
    pub fn selection(&self, h: &mut (impl UnitHackHost + ?Sized)) -> u32 {
        let mut selection = 0;
        let list = match self.mode {
            1 => HackList::Objects,
            2 => HackList::Players,
            _ => return selection,
        };
        h.list_selection(list, &mut selection);
        selection
    }

    /// 0x262aa5: in mode 1 with Shift or Ctrl held, a unit of the listed class placed at the tile: for the player
    /// list's player (counted past the empty slots and the local player) with Ctrl alone, else for the local player.
    pub fn place_unit(&self, h: &mut (impl UnitHackHost + ?Sized), tile: [f32; 2]) {
        if !h.has_tile(tile) {
            return;
        }
        let shift = h.key(HackKey::Shift) != 0;
        let control = h.key(HackKey::Control) != 0;
        if self.mode == 0 || !shift && !control {
            return;
        }
        if self.mode != 1 {
            return;
        }
        let unit_type = self.class_ids[self.selection(h) as usize];
        let mut entry = 0u32;
        let listed = !shift && {
            h.list_selection(HackList::Players, &mut entry) == LIST_OK
                || h.list_selection(HackList::Players, &mut entry) == LIST_ERROR_D
        };
        let player = if listed { listed_player(h, entry) } else { h.local_player() };
        h.send_place(unit_type, player, tile);
    }

    /// 0x262d66: the left button over the game view: a press finds the point (and does nothing more: the
    /// original's empty 0x157269), a release places a unit at the found tile.
    pub fn update(&self, h: &mut (impl UnitHackHost + ?Sized), location: [f32; 2]) {
        let inside = h.in_view(location);
        if h.left_just_pressed() {
            if inside {
                h.point_under(location);
            }
        } else if h.left_just_released() && inside {
            if let Some(point) = h.point_under(location) {
                self.place_unit(h, point);
            }
        }
    }
}

/// The player slot of the player list's entry `entry`: the slots counted past the empty ones and the local
/// player's.
fn listed_player(h: &mut (impl UnitHackHost + ?Sized), entry: u32) -> i32 {
    let mut slot = 0i32;
    let mut left = entry.wrapping_add(1);
    loop {
        slot += 1;
        while h.player_skipped(slot) {
            slot += 1;
        }
        left = left.wrapping_sub(1);
        if left == 0 {
            return slot;
        }
    }
}

#[cfg(test)]
mod tests;
