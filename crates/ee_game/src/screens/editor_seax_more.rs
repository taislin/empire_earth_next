//! More of `ee_screenscpp_seax`'s statements answered in Rust (UI round 14; were cases of Scenario Editor
//! Actions/EESEARust.cpp): the actions posted, the editor form's and the unit tab's calls (their Rust objects'), the
//! locks, the terrains' records, the elevation file's spec.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_ui::direct::{self, Cpp};

use crate::gamecpp::db_media::EeGameTerrain;
use crate::screens::editor_actions as a;
use crate::screens::editor_calls as calls;
use crate::screens::editor_form::*;
use crate::screens::editor_place as pl;
use crate::screens::editor_seax::*;
use crate::screens::editor_whole as w;

/// `EETerrainTable::Get(index)`: the loaded entry (the statements name a loaded terrain, as the C++ assumed).
fn terrain<'a>(index: i32) -> &'a EeGameTerrain {
    // SAFETY: a loaded terrain
    unsafe { &*(ee_data::db_tables::terrains().at(index as u32 as usize) as *const EeGameTerrain) }
}

/// `gUIManager->GetScenarioEditorForm()`'s Rust object.
fn editor() -> usize {
    crate::screens::editor_form_ffi::editor_rust() as usize
}

/// The editor's unit tab (`GetUnitTab()`).
fn unit_tab() -> usize {
    use crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS;
    calls::segr_tab(calls::sefm_get(editor(), EE_SCREENS_SEFM_GROUP + EE_SCREENS_SE_EDITOR_TAB_UNITS as u32))
}

/// The editor form's control `id` (`GetControlById`).
fn control(id: i32) -> Cpp {
    let form = crate::screens::ui_objects::editor_form();
    direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlById, id as u32 as isize, 0) as Cpp
}

/// `gUIManager->LockUIForCopyData()` (`unlock` false) or `UnlockUIForCopyData()`.
fn ui_copy_lock(unlock: bool) {
    let manager = crate::gamecpp::globals::get!(gUIManager);
    direct::manager_call(manager, ee_ui::managerobj::EeUiManagerCall::LockForCopy, unlock as isize, 0, 0);
}

/// The statements answered here; None for the C++ host's.
///
/// # Safety
/// The operands are what the statement reads and writes (`i` eight integers).
pub(crate) unsafe fn more(op: u32, p: usize, q: usize, i: *mut i32) -> Option<isize> {
    use crate::screens::editor_unit_ffi::{
        EE_SCREENS_SEUN_GET_UNDER_MOUSE, EE_SCREENS_SEUN_SELECT, EE_SCREENS_SEUN_UPDATE_SELECTION,
    };
    use crate::screens::input_direct::{world_write_lock, world_write_unlock};
    const SEA: u32 = EE_SCREENS_SEAX_SEA;
    const SEW: u32 = EE_SCREENS_SEAX_SEW;
    const SEP: u32 = EE_SCREENS_SEAX_SEP;
    const SEU: u32 = EE_SCREENS_SEAX_SEU;
    const TERRAIN_CLASS: u32 = SEA + a::EE_SCREENS_SEA_TERRAIN_CLASS;
    const STORE_MOUSE_TILE: u32 = SEA + a::EE_SCREENS_SEA_STORE_MOUSE_TILE;
    const SEW_POST: u32 = SEW + w::EE_SCREENS_SEW_OP_POST;
    const EXIT_EDITOR: u32 = SEW + w::EE_SCREENS_SEW_OP_EXIT_EDITOR;
    const REFRESH_GROUP: u32 = SEW + w::EE_SCREENS_SEW_OP_REFRESH_GROUP;
    const TERRAIN_AMBIENT: u32 = SEW + w::EE_SCREENS_SEW_OP_TERRAIN_AMBIENT;
    const SELECT_UNIT_TYPE: u32 = SEW + w::EE_SCREENS_SEW_OP_SELECT_UNIT_TYPE;
    const UNDER_MOUSE: u32 = SEP + pl::EE_SCREENS_SEP_UNDER_MOUSE;
    const SEP_POST: u32 = SEP + pl::EE_SCREENS_SEP_POST;
    const SELECTED_COUNT: u32 = SEU + a::EE_SCREENS_SEU_SELECTED_COUNT;
    const SELECTED: u32 = SEU + a::EE_SCREENS_SEU_SELECTED;
    const FIRST_SELECTED: u32 = SEU + a::EE_SCREENS_SEU_FIRST_SELECTED;
    const CLEAR: u32 = SEU + a::EE_SCREENS_SEU_CLEAR;
    const DESELECT_FIRST: u32 = SEU + a::EE_SCREENS_SEU_DESELECT_FIRST;
    const SELECT: u32 = SEU + a::EE_SCREENS_SEU_SELECT;
    const DESELECT: u32 = SEU + a::EE_SCREENS_SEU_DESELECT;
    const UPDATE_SELECTION: u32 = SEU + a::EE_SCREENS_SEU_UPDATE_SELECTION;
    const SEU_POST: u32 = SEU + a::EE_SCREENS_SEU_POST;
    // SAFETY: the statement's integers
    let n = |k: usize| unsafe { *i.add(k) };
    let form = |what: u32, a: i32, p: usize| {
        calls::sefm_call(editor(), what, a, p, core::ptr::null());
    };
    // the selection's unit `index` (`GetSelectedUnit`: the registry's unit of its id)
    let selected =
        |index: isize| crate::rts::units::ee_rts_unit_resolve(calls::sefm_selected(editor(), index)) as usize as isize;
    Some(match op {
        // ---- the actions posted (`gUserInterface->PostAction`)
        SEW_POST | SEP_POST | SEU_POST | EE_SCREENS_SEAX_POST_ACTION => {
            crate::screens::actions_ffi::ee_screens_actions_post(p as *mut c_void);
            0
        }
        // ---- the terrains
        TERRAIN_CLASS => {
            // SAFETY: the terrain's ambient classes (i1 an index among them)
            unsafe { *terrain(n(0)).members.mUnitClasses.add(n(1) as i32 as u32 as usize) as i32 as isize }
        }
        TERRAIN_AMBIENT => (terrain(n(0)).fields.mAmbientUnitChance > 0) as isize,
        EE_SCREENS_SEAX_TERRAIN_AMBIENTS_ONLY => terrain(n(0)).fields.mIsAmbientsOnly as isize,
        EE_SCREENS_SEAX_TERRAIN_NUM_CLASSES => terrain(n(0)).members.mUnitClassCount as i32 as isize,
        EE_SCREENS_SEAX_TERRAIN_CHANCE => terrain(n(0)).fields.mAmbientUnitChance as i32 as isize,
        // ---- the editor form and its unit tab
        EXIT_EDITOR => {
            form(EE_SCREENS_SEFM_EXIT_EDITOR, (n(0) != 0) as i32, 0);
            0
        }
        REFRESH_GROUP => {
            form(EE_SCREENS_SEFM_STORE_GROUP, 0, 0);
            0
        }
        SELECT_UNIT_TYPE => {
            calls::seun_call(unit_tab(), EE_SCREENS_SEUN_SELECT, 0, 0);
            0
        }
        UNDER_MOUSE => {
            // SAFETY: the live unit tab
            unsafe {
                crate::screens::editor_unit_ffi::ee_screens_seun_get(
                    unit_tab() as *const _,
                    EE_SCREENS_SEUN_GET_UNDER_MOUSE,
                ) as i32 as i32 as isize
            }
        }
        SELECTED_COUNT => calls::sefm_selected(editor(), -1) as u32 as isize,
        SELECTED => selected(q as u32 as isize),
        FIRST_SELECTED => {
            if calls::sefm_selected(editor(), -1) as u32 == 0 {
                0
            } else {
                selected(0)
            }
        }
        CLEAR => {
            form(EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0);
            0
        }
        DESELECT_FIRST => {
            form(EE_SCREENS_SEFM_DESELECT_FIRST, 0, 0);
            0
        }
        SELECT | EE_SCREENS_SEAX_EDITOR_SELECT_COMPLEX => {
            form(EE_SCREENS_SEFM_SELECT_UNIT, 0, p);
            0
        }
        DESELECT => {
            form(EE_SCREENS_SEFM_DESELECT_UNIT, 0, p);
            0
        }
        UPDATE_SELECTION | EE_SCREENS_SEAX_EDITOR_UPDATE_SELECTION => {
            calls::seun_call(unit_tab(), EE_SCREENS_SEUN_UPDATE_SELECTION, 0, 0);
            0
        }
        STORE_MOUSE_TILE => {
            use crate::screens::editor_ids::EE_SCREENS_SE_ELEVATION_PAINT;
            use crate::screens::shells_paint::EE_SCREENS_SKOP_PAINT_STORE_TILE;
            // SAFETY: the editor form's paint control; no floats
            unsafe {
                crate::screens::shells_ffi::ee_screens_shell_op_at(
                    control(EE_SCREENS_SE_ELEVATION_PAINT),
                    EE_SCREENS_SKOP_PAINT_STORE_TILE,
                    0,
                    0,
                    core::ptr::null_mut(),
                )
            };
            0
        }
        EE_SCREENS_SEAX_TECH_FILL => {
            // SAFETY: the editor form's tech list; no floats
            unsafe {
                crate::screens::shells_ffi::ee_screens_shell_op_at(
                    control(n(0)),
                    crate::screens::shells_tech::EE_SCREENS_SKOP_TECH_FILL,
                    n(1) as i64,
                    n(2) as i64,
                    core::ptr::null_mut(),
                )
            };
            0
        }
        EE_SCREENS_SEAX_PAINT_AREA => {
            // `SetPaintArea(GERectangle(i0, i1, i2, i3))`: the brush group's highlight (left, top, right, bottom)
            let g = calls::sefm_get(editor(), EE_SCREENS_SEFM_BRUSH_GROUP)
                as *mut crate::screens::editor_seplx::EeScreensSeBrushGroup;
            let v = |k: usize| n(k) as i32 as f32;
            // SAFETY: the editor's live brush group
            unsafe { ((*g).left, (*g).top, (*g).right, (*g).bottom) = (v(0), v(1), v(2), v(3)) };
            0
        }
        // ---- the locks
        EE_SCREENS_SEAX_WORLD_WRITE_UNLOCK => {
            world_write_unlock();
            0
        }
        EE_SCREENS_SEAX_WORLD_WRITE_LOCK => {
            world_write_lock();
            0
        }
        EE_SCREENS_SEAX_UI_UNLOCK => {
            ui_copy_lock(true);
            0
        }
        EE_SCREENS_SEAX_UI_LOCK => {
            ui_copy_lock(false);
            0
        }
        // ---- the elevation file's spec
        EE_SCREENS_SEAX_SPEC_NEW => crate::screens::fs_direct::spec_new() as isize,
        EE_SCREENS_SEAX_SPEC_DIRECTORY => {
            crate::screens::fs_direct::set_directory_startup(p as *mut _, b"data\\Scenarios\\Elevation Maps\\");
            0
        }
        EE_SCREENS_SEAX_SPEC_OPEN => crate::screens::fs_direct::spec_open_read(p) as isize,
        EE_SCREENS_SEAX_SPEC_CLOSE => {
            crate::screens::fs_direct::spec_close(p);
            0
        }
        EE_SCREENS_SEAX_SPEC_DELETE => {
            crate::screens::fs_direct::spec_delete(p);
            0
        }
        _ => return None,
    })
}
