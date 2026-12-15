//! The wall and gate placements' start and end (`EEUIBuildWall::Initialize` 0x256456, `Terminate` 0x2564a2;
//! `EEUIBuildGate::ClearGhostUnits` 0x2561c9, `Initialize` 0x2561ff, `Terminate` 0x256245) over their records
//! (`EeScreensBuildWallFields`, `EeScreensBuildGateFields`: the members from `mState` / `mUnitClass` on) and the
//! world's one-statement shims (EEUIBuildWall.cpp, EEUIBuildGate.cpp).

use super::editor_unit_ffi::{send_unit_event, UnitEvent};
use super::mouse_modes::Placement;
use crate::screens::hud_ctl::EeScreensPoint;
use crate::screens::mouse_modes::{EeScreensBuildGateFields, EeScreensBuildWallFields};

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

fn pl_gate_media(player: i32, unit_class: usize, load: bool) {
    let p = crate::gamecpp::records::g_player(player as usize);
    let unit_type = crate::gamecpp::records::uc(unit_class).mUnitType as i64;
    if load {
        crate::preload::set_unit_class_media(p, unit_type);
    } else {
        crate::gamecpp::h(crate::gamecpp::O::PlUnloadClassMedia, p, &[unit_type]);
    }
}

/// A nested callback may have replaced the editor. A retained placement
/// can still finish its own update but cannot dispatch to a different tab.
fn se_unit_call(owner: usize, event: UnitEvent) {
    use crate::screens::editor_form::EE_SCREENS_SEFM_GROUP;
    use crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS;
    let group = super::editor_form_ffi::active_handle(EE_SCREENS_SEFM_GROUP + EE_SCREENS_SE_EDITOR_TAB_UNITS as u32);
    if super::editor_groups_ffi::unit_parts(group) == owner {
        send_unit_event(group, event);
    }
}

pub fn ee_screens_wall_cancel(wall: &Placement<EeScreensBuildWallFields>) {
    if let Some(target) = wall.editor_tab() {
        se_unit_call(target, UnitEvent::CancelWall(target));
    } else {
        crate::screens::ui14a_direct::pl_main_cancel();
    }
}

pub fn ee_screens_wall_build(wall: &Placement<EeScreensBuildWallFields>) {
    if let Some(owner) = wall.editor_tab() {
        se_unit_call(owner, UnitEvent::PlaceWall);
    } else {
        let (start, end) = wall.get(|w| (w.start, w.end));
        crate::screens::ui14a_direct::pl_main_build_wall(start.x, start.y, end.x, end.y);
    }
}

pub fn ee_screens_gate_cancel(gate: &Placement<EeScreensBuildGateFields>) {
    if let Some(target) = gate.editor_tab() {
        se_unit_call(target, UnitEvent::CancelGate(target));
    } else {
        crate::screens::ui14a_direct::pl_main_cancel();
    }
}

pub fn ee_screens_gate_build(gate: &Placement<EeScreensBuildGateFields>, x: f32, y: f32, direction: i32) {
    if let Some(owner) = gate.editor_tab() {
        se_unit_call(owner, UnitEvent::PlaceGate);
    } else {
        crate::screens::ui14a_direct::pl_main_build_gate(x, y, direction);
    }
}

/// No point yet (-99, -99).
const NO_POINT: EeScreensPoint = EeScreensPoint { x: -99.0, y: -99.0 };

pub fn ee_screens_wall_initialize(wall: &Placement<EeScreensBuildWallFields>, player: i32) {
    wall.set(|w| {
        w.start = NO_POINT;
        w.end = NO_POINT;
        w.state = 0;
    });
    pl_wall_media(player, wall.get(|w| w.technology), true);
    wall.set(|w| w.player = player);
}

pub fn ee_screens_wall_terminate(wall: &Placement<EeScreensBuildWallFields>) {
    crate::screens::ui14a_direct::pl_unlock_cursor();
    let (player, technology) = wall.get(|w| (w.player, w.technology));
    pl_wall_media(player, technology, false);
}

pub fn ee_screens_gate_clear_ghosts(
    gate: &Placement<EeScreensBuildGateFields>,
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    let (player, wall_type) = gate.get(|g| (g.player, g.wall_type));
    crate::screens::ui14a_direct::pl_gate_unhighlight(player, wall_type);
    let _ghosts = session.ghost_units.section.lock();
    crate::gamecpp::world::clear_ghosts(owner);
}

pub fn ee_screens_gate_initialize(gate: &Placement<EeScreensBuildGateFields>, player: i32) {
    crate::screens::ui14a_direct::pl_gate_highlight(player, gate.get(|g| g.wall_type));
    gate.set(|g| {
        g.tile_x = -99;
        g.tile_y = -99;
        g.direction = 2;
        g.player = player;
    });
    pl_gate_media(player, gate.get(|g| g.unit_class), true);
}

pub fn ee_screens_gate_terminate(
    gate: &Placement<EeScreensBuildGateFields>,
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    ee_screens_gate_clear_ghosts(gate, owner, session);
    crate::screens::ui14a_direct::pl_unlock_cursor();
    let (player, unit_class) = gate.get(|g| (g.player, g.unit_class));
    pl_gate_media(player, unit_class, false);
}
