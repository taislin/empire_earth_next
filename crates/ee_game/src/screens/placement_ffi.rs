//! The wall and gate placements' start and end (`EEUIBuildWall::Initialize` 0x256456, `Terminate` 0x2564a2;
//! `EEUIBuildGate::ClearGhostUnits` 0x2561c9, `Initialize` 0x2561ff, `Terminate` 0x256245) over their records
//! (`EeScreensBuildWallFields`, `EeScreensBuildGateFields`: the members from `mState` / `mUnitClass` on) and the
//! world's one-statement shims (EEUIBuildWall.cpp, EEUIBuildGate.cpp).

use core::ffi::c_void;

use crate::screens::hud_ctl::{EeScreensPoint, Rec};
use crate::screens::mouse_modes::{EeScreensBuildGateFields, EeScreensBuildWallFields};

#[cfg(not(test))]
fn pl_wall_media(player: i32, technology: i32, load: bool) {
    let p = crate::gamecpp::records::g_player(player as usize);
    let tree = crate::tech_tree::objects::player_tree(p);
    let unit_class = crate::tech_tree::objects::tree_data(tree, technology).mUnitClass as i64;
    if load {
        crate::preload::set_unit_class_media(p, unit_class);
    } else {
        crate::gamecpp::h(crate::gamecpp::O::PlUnloadClassMedia, p, &[unit_class]);
    }
}

#[cfg(test)]
fn pl_wall_media(_player: i32, _technology: i32, _load: bool) {}

#[cfg(not(test))]
fn pl_gate_media(player: i32, unit_class: *mut c_void, load: bool) {
    let p = crate::gamecpp::records::g_player(player as usize);
    let unit_type = crate::gamecpp::records::uc(unit_class as usize).mUnitType as i64;
    if load {
        crate::preload::set_unit_class_media(p, unit_type);
    } else {
        crate::gamecpp::h(crate::gamecpp::O::PlUnloadClassMedia, p, &[unit_type]);
    }
}

#[cfg(test)]
fn pl_gate_media(_player: i32, _unit_class: *mut c_void, _load: bool) {}

/// Calls `gUIManager->GetScenarioEditorForm()->UnitCall(what, 0, arg)`.
#[cfg(not(test))]
fn se_unit_call(what: u32, arg: *mut c_void) {
    use crate::screens::editor_form::EE_SCREENS_SEFM_GROUP;
    use crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS;
    let group = super::editor_form_ffi::active_handle(EE_SCREENS_SEFM_GROUP + EE_SCREENS_SE_EDITOR_TAB_UNITS as u32);
    crate::screens::editor_calls::seun_call(group, what, 0, arg as usize);
}

#[cfg(test)]
fn se_unit_call(_what: u32, _arg: *mut c_void) {}

/// `EEUIBuildWall()` (`editor`: `EESEUIBuildWall()`).
pub fn ee_screens_wall_new(editor: bool) -> EeScreensBuildWallFields {
    EeScreensBuildWallFields::new(editor)
}

/// `EEUIBuildGate()` (`editor`: `EESEUIBuildGate()`).
pub fn ee_screens_gate_new(editor: bool) -> EeScreensBuildGateFields {
    EeScreensBuildGateFields::new(editor)
}

// Return the editor tool's identity, ending the borrow before Cancel can reenter
// the unit tab. The editor reads the placement again while it ends the mode.
fn editor_target<T>(tool: &Rec<T>, editor: impl FnOnce(&T) -> bool) -> Option<*mut c_void> {
    let mut target = None;
    tool.set(|record| {
        if editor(record) {
            target = Some(core::ptr::from_mut(record).cast());
        }
    });
    target
}

pub fn ee_screens_wall_cancel(wall: &Rec<EeScreensBuildWallFields>) {
    if let Some(target) = editor_target(wall, |w| w.editor) {
        se_unit_call(crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_CANCEL_WALL, target);
    } else {
        crate::screens::ui14a_direct::pl_main_cancel();
    }
}

pub fn ee_screens_wall_build(wall: &Rec<EeScreensBuildWallFields>) {
    let (editor, start, end) = wall.get(|w| (w.editor, w.start, w.end));
    if editor {
        se_unit_call(crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_PLACE_WALL, core::ptr::null_mut());
    } else {
        crate::screens::ui14a_direct::pl_main_build_wall(start.x, start.y, end.x, end.y);
    }
}

pub fn ee_screens_gate_cancel(gate: &Rec<EeScreensBuildGateFields>) {
    if let Some(target) = editor_target(gate, |g| g.editor) {
        se_unit_call(crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_CANCEL_GATE, target);
    } else {
        crate::screens::ui14a_direct::pl_main_cancel();
    }
}

pub fn ee_screens_gate_build(gate: &Rec<EeScreensBuildGateFields>, x: f32, y: f32, direction: i32) {
    if gate.get(|g| g.editor) {
        se_unit_call(crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_PLACE_GATE, core::ptr::null_mut());
    } else {
        crate::screens::ui14a_direct::pl_main_build_gate(x, y, direction);
    }
}

/// No point yet (-99, -99).
const NO_POINT: EeScreensPoint = EeScreensPoint { x: -99.0, y: -99.0 };

pub fn ee_screens_wall_initialize(wall: &Rec<EeScreensBuildWallFields>, player: i32) {
    wall.set(|w| {
        w.start = NO_POINT;
        w.end = NO_POINT;
        w.state = 0;
    });
    pl_wall_media(player, wall.get(|w| w.technology), true);
    wall.set(|w| w.player = player);
}

pub fn ee_screens_wall_terminate(wall: &Rec<EeScreensBuildWallFields>) {
    crate::screens::ui14a_direct::pl_unlock_cursor();
    let (player, technology) = wall.get(|w| (w.player, w.technology));
    pl_wall_media(player, technology, false);
}

pub fn ee_screens_gate_clear_ghosts(gate: &Rec<EeScreensBuildGateFields>) {
    let (player, wall_type) = gate.get(|g| (g.player, g.wall_type));
    crate::screens::ui14a_direct::pl_gate_unhighlight(player, wall_type);
    crate::screens::es_direct::ghosts_lock_enter();
    crate::screens::cpp_direct::world_clear_ghosts();
    crate::screens::es_direct::ghosts_lock_leave();
}

pub fn ee_screens_gate_initialize(gate: &Rec<EeScreensBuildGateFields>, player: i32) {
    crate::screens::ui14a_direct::pl_gate_highlight(player, gate.get(|g| g.wall_type));
    gate.set(|g| {
        g.tile_x = -99;
        g.tile_y = -99;
        g.direction = 2;
        g.player = player;
    });
    pl_gate_media(player, gate.get(|g| g.unit_class), true);
}

pub fn ee_screens_gate_terminate(gate: &Rec<EeScreensBuildGateFields>) {
    ee_screens_gate_clear_ghosts(gate);
    crate::screens::ui14a_direct::pl_unlock_cursor();
    let (player, unit_class) = gate.get(|g| (g.player, g.unit_class));
    pl_gate_media(player, unit_class, false);
}
