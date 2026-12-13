//! The statements' host for `editor_seax.rs`: `ee_screenscpp_seax` (`Scenario Editor Actions/EESEARust.cpp`).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;
use ee_base::math::types::GeTransformation;

use ee_sim::world::view::WorldRead;

use crate::gamecpp::records::{g_fields, try_with_unit, unit_handle_opt, with_unit_mut};
use crate::screens::editor_actions::{EE_SCREENS_SEU_CONTAINER, EE_SCREENS_SEU_IS_SELECTED, EE_SCREENS_SEU_NEXT_PART};
use crate::screens::editor_seax::*;
use crate::screens::editor_whole::{
    EE_SCREENS_SEW_OP_IN_EDITOR, EE_SCREENS_SEW_OP_MAP_SIZE, EE_SCREENS_SEW_OP_MAX_PLAYERS,
    EE_SCREENS_SEW_OP_SET_MAX_PLAYERS,
};

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::seax as ee_screenscpp_seax;
}

/// An op of the C++'s merged hosts in `ee_screenscpp_seax` (`EE_SCREENS_SEAX_SEA` + an `EE_SCREENS_SEA_*` op, `_SEW` +
/// `EE_SCREENS_SEW_OP_*`, `_SEP` + `EE_SCREENS_SEP_*`, `_SEU` + `EE_SCREENS_SEU_*`).
pub(crate) fn host(
    op: u32,
    p: usize,
    q: usize,
    mut t: Option<&mut GeTransformation>,
    i: &[i32],
    f: &mut [f32],
) -> isize {
    if let Some(r) = record(op, p, i[0]) {
        return r;
    }
    #[cfg(not(test))]
    if let Some(r) = crate::screens::editor_seax_native::native(op, p, q, t.as_deref_mut(), i, f) {
        return r;
    }
    if let Some(r) = crate::screens::editor_tech::seax(op, p) {
        return r;
    }
    sys::ee_screenscpp_seax(op, p as *mut c_void, q as *mut c_void, t, i, f)
}

/// Resolve class handles through the registered class table. An expired ghost
/// or class has no attributes.
fn class_value(op: u32, handle: u64) -> isize {
    crate::gamecpp::records::try_with_class(handle as usize, |class| class_member(op, class)).flatten().unwrap_or(0)
}

/// Record statements use unit handles and do not keep borrows across callbacks.
fn record(op: u32, p: usize, i0: i32) -> Option<isize> {
    const IN_EDITOR: u32 = EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_IN_EDITOR;
    const MAP_SIZE: u32 = EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_MAP_SIZE;
    const MAX_PLAYERS: u32 = EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_MAX_PLAYERS;
    const SET_MAX_PLAYERS: u32 = EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_SET_MAX_PLAYERS;
    const IS_SELECTED: u32 = EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_IS_SELECTED;
    const NEXT_PART: u32 = EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_NEXT_PART;
    const CONTAINER: u32 = EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_CONTAINER;
    #[cfg(not(test))]
    const REFERENCE: u32 = EE_SCREENS_SEAX_SEW + crate::screens::editor_whole::EE_SCREENS_SEW_OP_REFERENCE;
    #[cfg(not(test))]
    const DEREFERENCE: u32 = EE_SCREENS_SEAX_SEW + crate::screens::editor_whole::EE_SCREENS_SEW_OP_DEREFERENCE;
    let ghost = || ee_sim::units::obj_fields::with_ghost(p as u64, |g| g.fields).unwrap_or_default();
    let linked = |part| unit_handle_opt(part) as isize;
    Some(match op {
        // the actions' and events' references (UReferenceCounter's: Rust's)
        #[cfg(not(test))]
        REFERENCE => {
            crate::gamecpp::game_actions_cpp_host::retain(p);
            0
        }
        #[cfg(not(test))]
        EE_SCREENS_SEAX_EVENT_DEREFERENCE => {
            crate::screens::game_event::release(p);
            0
        }
        #[cfg(not(test))]
        DEREFERENCE | EE_SCREENS_SEAX_DEREFERENCE_ACTION => {
            crate::gamecpp::game_actions_cpp_host::release(p);
            0
        }
        IN_EDITOR => crate::screens::ui_objects::in_scenario_editor() as isize,
        MAP_SIZE => crate::screens::uit_direct::mm_map_size() as isize,
        MAX_PLAYERS => g_fields().mMaxPlayers as i32 as isize,
        SET_MAX_PLAYERS => {
            g_fields().mMaxPlayers = i0 as i32;
            0
        }
        IS_SELECTED | EE_SCREENS_SEAX_COMPLEX_EDITOR_SELECTED => {
            try_with_unit(p, |u| u.rts.mIsEditorSelected as isize).unwrap_or(0)
        }
        NEXT_PART | EE_SCREENS_SEAX_COMPLEX_NEXT => linked(try_with_unit(p, |u| u.complex.mNextPart).flatten()),
        CONTAINER => linked(try_with_unit(p, |u| u.complex.mContainer).flatten()),
        EE_SCREENS_SEAX_UNIT_PREVIOUS_PART => {
            let complex = crate::gamecpp::records::complex_of(p);
            linked(try_with_unit(complex, |u| u.complex.mPreviousPart).flatten())
        }
        #[cfg(not(test))]
        EE_SCREENS_SEAX_GRAPHICS_PAUSED => crate::rts::graphics::is_paused() as isize,
        EE_SCREENS_SEAX_PLAYER_OBSERVER => crate::screens::uit_direct::mg_player_observer(p) as isize,
        EE_SCREENS_SEAX_RTS_UNIT_PLAYER_ID | EE_SCREENS_SEAX_ATC_REMOVE => {
            let atc = {
                let t = WorldRead::begin();
                let Some(unit) = crate::gamecpp::records::arena_unit_view(&t, p as u64) else { return Some(0) };
                let Some(player) = unit.player() else { return Some(0) };
                if op == EE_SCREENS_SEAX_RTS_UNIT_PLAYER_ID {
                    return Some(player.id() as i32 as isize);
                }
                let Some(class) = unit.class() else { return Some(0) };
                let kind = class.unit_class().fields.mAirTrafficType as usize;
                kind.checked_sub(1).and_then(|i| player.objects().get().mAirTraffic.get(i).copied().flatten())
            };
            if let Some(atc) = atc {
                ee_sim::units::atc::ee_units_atc_remove_airport(atc, p as *mut c_void);
            }
            0
        }
        EE_SCREENS_SEAX_GHOST_TYPE | EE_SCREENS_SEAX_GHOST_CLASS_TILE_SIZE => {
            class_value(op, ghost().class_handle() as u64)
        }
        EE_SCREENS_SEAX_GHOST_TILE_X => ghost().mTileX as i32 as isize,
        EE_SCREENS_SEAX_GHOST_TILE_Y => ghost().mTileY as i32 as isize,
        EE_SCREENS_SEAX_GHOST_ANIMATION => ghost().mAnimation as i32 as isize,
        EE_SCREENS_SEAX_GHOST_CAN_PLACE => ghost().mCanPlace as isize,
        EE_SCREENS_SEAX_UNIT_COMPLEX => crate::gamecpp::records::complex_of(p) as isize,
        EE_SCREENS_SEAX_COMPLEX_ID | EE_SCREENS_SEAX_UNIT_ID | EE_SCREENS_SEAX_FACING => {
            try_with_unit(p, |u| unit_member(op, u)).flatten().unwrap_or(0)
        }
        EE_SCREENS_SEAX_CLASS_TYPE | EE_SCREENS_SEAX_CLASS_PITCHES => class_value(op, p as u64),
        EE_SCREENS_SEAX_SET_FACING | EE_SCREENS_SEAX_UNIT_SET_TILE_X | EE_SCREENS_SEAX_UNIT_SET_TILE_Y => {
            let value = match op {
                EE_SCREENS_SEAX_UNIT_SET_TILE_X => crate::gamecpp::editor_actions_host::kept_long(0),
                EE_SCREENS_SEAX_UNIT_SET_TILE_Y => crate::gamecpp::editor_actions_host::kept_long(1),
                _ => i0,
            };
            with_unit_mut(p, |u| set_unit_member(op, u, value));
            0
        }
        _ => return None,
    })
}

/// The C++ statements.
pub(crate) struct Seax;

impl SeaxHost for Seax {
    fn snapshot_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        #[cfg(not(test))]
        {
            crate::gamecpp::map::editor_tile_at(x, y, |tile| tile.unit_snapshot()).unwrap_or_default()
        }
        #[cfg(test)]
        {
            unreachable!("no live editor map in tests at ({x}, {y})")
        }
    }

    fn elevation_tool(&self) -> crate::screens::editor_elevation::ElevationTool {
        crate::screens::editor_form_ffi::editor_snapshot().elevation.tool
    }

    fn read_file(&mut self, spec: usize, buf: &mut [u8]) -> usize {
        let (_, read) = ee_base::fs::CppFile(spec as *mut c_void).as_file_mut().read_bytes(buf);
        read.unwrap_or_default() as usize
    }

    fn set_file(&mut self, spec: usize, file: &[u8]) {
        crate::screens::fs_direct::spec_set_file(spec, crate::screens::game_cpp::EeScreensShimText::of(file));
    }

    fn x(&mut self, op: u32, a: &mut SeaxArgs) -> isize {
        host(op, a.p, a.q, Some(&mut a.t), &a.i, &mut a.f)
    }
}
