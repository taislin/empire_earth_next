//! The statements' host for `editor_seax.rs`: `ee_screenscpp_seax` (`Scenario Editor Actions/EESEARust.cpp`).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_sim::world::view::WorldRead;

use crate::app::game_options::EeAppOptionsFields;
use crate::gamecpp::records::{cx_fields, g_fields, ghost_fields, pl_rts, uc_fields, un_rts};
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
///
/// # Safety
/// The operands are what the op reads and writes.
pub(crate) unsafe fn host(op: u32, p: *mut c_void, q: *mut c_void, t: *mut f32, i: *mut i32, f: *mut f32) -> isize {
    // SAFETY: the op's operands (a record statement reads i0 only)
    if let Some(r) = unsafe { record(op, p as usize, || *i) } {
        return r;
    }
    #[cfg(not(test))]
    // SAFETY: the op's operands
    if let Some(r) = unsafe { crate::screens::editor_seax_native::native(op, p as usize, q as usize, t, i, f) } {
        return r;
    }
    if let Some(r) = crate::screens::editor_tech::seax(op, p as usize) {
        return r;
    }
    unsafe { sys::ee_screenscpp_seax(op, p, q, t, i, f) }
}

/// A statement that only reads or stores a member of a Rust record of the object p (or of a global's), answered
/// here (were `ee_screenscpp_seax` cases): None for the C++'s. `i0` the statement's first integer.
///
/// # Safety
/// p is the live object the op names (a unit, a complex unit, a class, a player, a ghost, the game options).
unsafe fn record(op: u32, p: usize, i0: impl FnOnce() -> i32) -> Option<isize> {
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
    #[cfg(not(test))]
    let graphics = crate::gamecpp::globals::get!(gGraphics) as usize;
    // SAFETY: (every read and store) the live object's records, as the C++ statements read them
    unsafe {
        let ghost = || &mut *ghost_fields(p);
        // `sSeaxLong[k]` (LONG_GET's (int32_t))
        let kept_long = |k: i32| {
            let n = core::ptr::null_mut();
            let mut i = [k, 0, 0, 0, 0, 0, 0, 0];
            sys::ee_screenscpp_seax(EE_SCREENS_SEAX_LONG_GET, n, n, n.cast(), i.as_mut_ptr(), n.cast()) as i32
        };
        Some(match op {
            // the actions' and events' references (UReferenceCounter's: Rust's)
            #[cfg(not(test))]
            REFERENCE => {
                crate::screens::obj_direct::ref_reference(p);
                0
            }
            #[cfg(not(test))]
            DEREFERENCE | EE_SCREENS_SEAX_DEREFERENCE_ACTION | EE_SCREENS_SEAX_EVENT_DEREFERENCE => {
                crate::screens::obj_direct::ref_release(p);
                0
            }
            IN_EDITOR => crate::screens::ui_objects::in_scenario_editor() as isize,
            MAP_SIZE => (*crate::gamecpp::map::map_rts(crate::gamecpp::map::world_map())).mSize as i32 as isize,
            MAX_PLAYERS => g_fields().mMaxPlayers as i32 as isize,
            SET_MAX_PLAYERS => {
                g_fields().mMaxPlayers = i0() as i32;
                0
            }
            IS_SELECTED | EE_SCREENS_SEAX_COMPLEX_EDITOR_SELECTED => (*un_rts(p)).mIsEditorSelected as isize,
            NEXT_PART | EE_SCREENS_SEAX_COMPLEX_NEXT => {
                crate::gamecpp::records::unit_handle_opt((*cx_fields(p)).mNextPart) as isize
            }
            CONTAINER => crate::gamecpp::records::unit_handle_opt((*cx_fields(p)).mContainer) as isize,
            EE_SCREENS_SEAX_UNIT_PREVIOUS_PART => crate::gamecpp::records::unit_handle_opt(
                (*cx_fields(crate::gamecpp::records::complex_of(p))).mPreviousPart,
            ) as isize,
            #[cfg(not(test))]
            EE_SCREENS_SEAX_GRAPHICS_PAUSED => {
                use crate::rts::graphics::GraphicsCpp;
                (*ee_base::shim::ShimFfi.fields(graphics)).mIsPaused as isize
            }
            EE_SCREENS_SEAX_OPTIONS_MAP_SIZE => {
                (*(p as *mut EeAppOptionsFields)).mMapSize = i0() as u32;
                0
            }
            EE_SCREENS_SEAX_OPTIONS_EPOCH => {
                (*(p as *mut EeAppOptionsFields)).mEpochStart = i0() as i32;
                0
            }
            EE_SCREENS_SEAX_PLAYER_OBSERVER => (*pl_rts(p)).mObserverMode as isize,
            EE_SCREENS_SEAX_RTS_UNIT_PLAYER_ID => {
                let t = WorldRead::begin();
                crate::gamecpp::records::arena_unit_view(&t, p as u64)
                    .and_then(|u| u.player())
                    .map_or(0, |pl| pl.id() as i32 as isize)
            }
            EE_SCREENS_SEAX_GHOST_TYPE => (*uc_fields(ghost().mUnitClass as usize)).mUnitType as isize,
            EE_SCREENS_SEAX_GHOST_TILE_X => ghost().mTileX as i32 as isize,
            EE_SCREENS_SEAX_GHOST_TILE_Y => ghost().mTileY as i32 as isize,
            EE_SCREENS_SEAX_GHOST_CLASS_TILE_SIZE => {
                (*uc_fields(ghost().mUnitClass as usize)).mTileSize as i32 as isize
            }
            EE_SCREENS_SEAX_GHOST_ANIMATION => ghost().mAnimation as i32 as isize,
            EE_SCREENS_SEAX_GHOST_CAN_PLACE => ghost().mCanPlace as isize,
            EE_SCREENS_SEAX_UNIT_COMPLEX => crate::gamecpp::records::complex_of(p) as isize,
            EE_SCREENS_SEAX_COMPLEX_ID | EE_SCREENS_SEAX_UNIT_ID => {
                crate::gamecpp::records::with_unit(p, |u| u.rts.mUnitID as i32 as isize)
            }
            EE_SCREENS_SEAX_CLASS_TYPE => (*uc_fields(p)).mUnitType as isize,
            EE_SCREENS_SEAX_CLASS_PITCHES => (*uc_fields(p)).mPitchesWithTerrain as isize,
            EE_SCREENS_SEAX_FACING => (*cx_fields(p)).mFacing as isize,
            EE_SCREENS_SEAX_SET_FACING => {
                (*cx_fields(p)).mFacing = i0() as u32;
                0
            }
            // the quick save's record (its cast)
            EE_SCREENS_SEAX_QUICK_SAVE_NOT_LOAD => {
                (*ga_fields(p)).mIsLoad = false;
                0
            }
            EE_SCREENS_SEAX_QUICK_SAVE_WRITE => {
                (*ga_fields(p)).mWriteToFile = true;
                0
            }
            // the closest tile's x, y (the statements' kept longs)
            EE_SCREENS_SEAX_UNIT_SET_TILE_X => {
                (*un_rts(p)).mTileX = kept_long(0) as i32;
                0
            }
            EE_SCREENS_SEAX_UNIT_SET_TILE_Y => {
                (*un_rts(p)).mTileY = kept_long(1) as i32;
                0
            }
            _ => return None,
        })
    }
}

/// The C++ statements.
pub(crate) struct Seax;

impl SeaxHost for Seax {
    fn x(&mut self, op: u32, a: &mut SeaxArgs) -> isize {
        // SAFETY: the statement's operands
        if let Some(r) = unsafe { record(op, a.p, || a.i[0]) } {
            return r;
        }
        #[cfg(not(test))]
        // SAFETY: the statement's operands
        if let Some(r) = unsafe {
            crate::screens::editor_seax_native::native(
                op,
                a.p,
                a.q,
                a.t.as_mut_ptr(),
                a.i.as_mut_ptr(),
                a.f.as_mut_ptr(),
            )
        } {
            return r;
        }
        if let Some(r) = crate::screens::editor_tech::seax(op, a.p) {
            return r;
        }
        // the lasso's picked ids (were EESEARust.cpp's sSeaxIDs): gUnitPicker's box pick of every player's units of
        // the type in the screen rectangle `p`
        match op {
            EE_SCREENS_SEAX_IDS_CLEAR => SEAX_IDS.lock().unwrap().clear(),
            EE_SCREENS_SEAX_PICK => {
                let picker = crate::gamecpp::picker::unit_picker();
                let rectangle = a.p as *const c_void;
                // SAFETY: the game's picker, the caller's rectangle
                let ids = unsafe {
                    crate::gamecpp::picker::pick_ids(picker, rectangle, true, core::ptr::null_mut(), a.i[0] as i32)
                };
                *SEAX_IDS.lock().unwrap() = ids;
            }
            EE_SCREENS_SEAX_IDS_COUNT => return SEAX_IDS.lock().unwrap().len() as isize,
            EE_SCREENS_SEAX_ID => return SEAX_IDS.lock().unwrap()[a.i[0] as usize] as isize,
            // SAFETY: the statement's operands
            _ => {
                return unsafe {
                    sys::ee_screenscpp_seax(
                        op,
                        a.p as *mut c_void,
                        a.q as *mut c_void,
                        a.t.as_mut_ptr(),
                        a.i.as_mut_ptr(),
                        a.f.as_mut_ptr(),
                    )
                }
            }
        }
        0
    }
}

/// The lasso's picked ids (`EE_SCREENS_SEAX_PICK`'s).
static SEAX_IDS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_statements_read_and_store_the_objects_records() {
        let mut unit = ee_sim::world::unit::Unit::new(true);
        let u = &mut unit as *mut ee_sim::world::unit::Unit as usize;
        let mut class = ee_sim::world::UnitClass::new();
        let c = &mut class as *mut ee_sim::world::UnitClass as usize;
        // SAFETY: live Unit, UnitClass, and ghost storage
        unsafe {
            (*uc_fields(c)).mUnitType = 77;
            (*uc_fields(c)).mPitchesWithTerrain = true;
            (*un_rts(u)).mUnitID = 0xffff_fffe;
            assert_eq!(record(EE_SCREENS_SEAX_CLASS_TYPE, c, || 0), Some(77));
            assert_eq!(record(EE_SCREENS_SEAX_CLASS_PITCHES, c, || 0), Some(1));
            assert_eq!(record(EE_SCREENS_SEAX_UNIT_ID, u, || 0), Some(-2), "(int32_t) of the id");
            assert_eq!(record(EE_SCREENS_SEAX_SET_FACING, u, || 5), Some(0));
            assert_eq!((*cx_fields(u)).mFacing, 5);
            assert_eq!(record(EE_SCREENS_SEAX_FACING, u, || 0), Some(5));
            let mut ghost = vec![0u64; 0x200];
            let gp = ghost.as_mut_ptr() as usize;
            let g = &mut *ghost_fields(gp);
            g.mTileX = -3;
            g.mCanPlace = true;
            (*uc_fields(c)).mTileSize = 4;
            g.mUnitClass = c as *mut _;
            assert_eq!(record(EE_SCREENS_SEAX_GHOST_TILE_X, gp, || 0), Some(-3));
            assert_eq!(record(EE_SCREENS_SEAX_GHOST_CAN_PLACE, gp, || 0), Some(1));
            assert_eq!(record(EE_SCREENS_SEAX_GHOST_CLASS_TILE_SIZE, gp, || 0), Some(4));
            // the C++'s statements
            assert_eq!(record(EE_SCREENS_SEAX_POST_ACTION, o, || 0), None);
        }
    }
}
