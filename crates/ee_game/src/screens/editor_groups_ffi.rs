//! `extern "C"` for the scenario editor's tab groups as Rust objects (`editor_groups.rs`): a group holds its tab's
//! FFI object (`editor_map_ffi.rs` .. `editor_instructions_ffi.rs`), made, called by slot and freed here. The C++
//! `EEUIFSEMainGroup` and its seven subclasses are gone: the editor form's slots hold the groups, and a C++ caller of
//! a tab's own member asks for the tab (`ee_screens_segr_tab`) and calls its FFI.

use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use crate::screens::editor_elevation::*;
use crate::screens::editor_elevation_ffi::*;
use crate::screens::editor_form::*;
use crate::screens::editor_groups::*;
use crate::screens::editor_instructions::*;
use crate::screens::editor_instructions_ffi::*;
use crate::screens::editor_map::*;
use crate::screens::editor_map_ffi::*;
use crate::screens::editor_players_ffi::*;
use crate::screens::editor_terrain::*;
use crate::screens::editor_terrain_ffi::*;
use crate::screens::editor_tscreen_ffi::*;
use crate::screens::editor_unit_ffi::*;

/// A tab group (opaque handle type; its integer value is 1-based `tab + 1` into [`GROUPS`]).
pub struct EeScreensSeGroup;

#[derive(Clone)]
enum TabObj {
    None,
    Map(Arc<MapTab>),
    Elevation(Arc<ElevationTab>),
    Terrain(Arc<TerrainTab>),
    Raw(usize),
}

struct GroupState {
    tab: u32,
    obj: Mutex<TabObj>,
    parts: usize,
}

const TAB_COUNT: usize = 7;

static GROUPS: Mutex<[Option<Arc<GroupState>>; TAB_COUNT]> = Mutex::new([const { None }; TAB_COUNT]);

fn group_slot(g: usize) -> Option<usize> {
    let idx = g.checked_sub(1)?;
    (idx < TAB_COUNT).then_some(idx)
}

fn get_group(g: usize) -> Option<Arc<GroupState>> {
    let idx = group_slot(g)?;
    GROUPS.lock().unwrap_or_else(|e| e.into_inner())[idx].clone()
}

/// Returns the active [`MapTab`] for group or tab token `g`, if present.
pub fn map_tab(g: usize) -> Option<Arc<MapTab>> {
    let group = get_group(g)?;
    let guard = group.obj.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        TabObj::Map(t) => Some(t.clone()),
        _ => None,
    }
}

/// Returns the active [`TerrainTab`] for group or tab token `g`, if present.
pub fn terrain_tab(g: usize) -> Option<Arc<TerrainTab>> {
    let group = get_group(g)?;
    let guard = group.obj.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        TabObj::Terrain(t) => Some(t.clone()),
        _ => None,
    }
}

/// `CreateTabGroup`: the tab `tab`'s group, its controls made on `form` from the control index `*index` (advanced);
/// `scroll` and `brushes` the form's edge scroll and brush group (the elevation and terrain tabs'), `players` its
/// player combo box (the unit and player tabs'), `parts` the unit tab's C++ shell.
///
/// # Safety
/// `index` points at the form's next control index; the pointers are the form's.
pub unsafe fn ee_screens_segr_new(
    tab: u32,
    form: *mut c_void,
    scroll: *mut c_void,
    brushes: *mut c_void,
    players: *mut c_void,
    parts: *mut c_void,
    index: *mut u32,
) -> *mut EeScreensSeGroup {
    let idx = tab as usize;
    if idx >= TAB_COUNT {
        return core::ptr::null_mut();
    }
    let id = idx + 1;
    let group = Arc::new(GroupState { tab, obj: Mutex::new(TabObj::None), parts: parts as usize });
    GROUPS.lock().unwrap_or_else(|e| e.into_inner())[idx] = Some(group.clone());
    let shell = id as *mut c_void;
    let obj = unsafe {
        match tab {
            TAB_MAP => TabObj::Map(ee_screens_semp_new(shell, form, &mut *index)),
            TAB_ELEVATION => TabObj::Elevation(ee_screens_seel_new(form, scroll, brushes, &mut *index)),
            TAB_TERRAIN => TabObj::Terrain(ee_screens_setn_new(shell, form, scroll, brushes, index)),
            TAB_UNITS => TabObj::Raw(ee_screens_seun_new(parts, form, players, index) as usize),
            TAB_TRIGGERS => TabObj::Raw(ee_screens_sets_new(form, index) as usize),
            TAB_PLAYERS => TabObj::Raw(ee_screens_sepl_new(form, players, index) as usize),
            TAB_INSTRUCTIONS => TabObj::Raw(ee_screens_sein_new(form, index) as usize),
            _ => TabObj::None,
        }
    };
    *group.obj.lock().unwrap_or_else(|e| e.into_inner()) = obj;
    id as *mut EeScreensSeGroup
}

/// The destructor: the tab freed (its controls deleted), the group freed -> the unit tab's C++ parts, for the C++ to
/// delete (NULL for the other tabs).
pub fn ee_screens_segr_free(g: *mut EeScreensSeGroup) -> *mut c_void {
    let Some(idx) = group_slot(g as usize) else {
        return core::ptr::null_mut();
    };
    let Some(group) = GROUPS.lock().unwrap_or_else(|e| e.into_inner())[idx].take() else {
        return core::ptr::null_mut();
    };
    let obj = core::mem::replace(&mut *group.obj.lock().unwrap_or_else(|e| e.into_inner()), TabObj::None);
    match (group.tab, obj) {
        (TAB_MAP, TabObj::Map(t)) => ee_screens_semp_free(&t),
        (TAB_ELEVATION, TabObj::Elevation(t)) => ee_screens_seel_free(&t),
        (TAB_TERRAIN, TabObj::Terrain(t)) => ee_screens_setn_free(&t),
        (TAB_UNITS, TabObj::Raw(p)) => unsafe { ee_screens_seun_free(p as *mut _) },
        (TAB_TRIGGERS, TabObj::Raw(p)) => unsafe { ee_screens_sets_free(p as *mut _) },
        (TAB_PLAYERS, TabObj::Raw(p)) => unsafe { ee_screens_sepl_free(p as *mut _) },
        (TAB_INSTRUCTIONS, TabObj::Raw(p)) => unsafe { ee_screens_sein_free(p as *mut _) },
        _ => {}
    }
    group.parts as *mut c_void
}

/// The group's tab's FFI object (an `EeScreensSeMap*` .. `EeScreensSeInstructions*` by its tab; NULL for NULL, and
/// while the tab is being made).
pub fn ee_screens_segr_tab(g: *const EeScreensSeGroup) -> *mut c_void {
    let Some(group) = get_group(g as usize) else {
        return core::ptr::null_mut();
    };
    let guard = group.obj.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        TabObj::None => core::ptr::null_mut(),
        TabObj::Map(_) | TabObj::Elevation(_) | TabObj::Terrain(_) => (group.tab as usize + 1) as *mut c_void,
        TabObj::Raw(p) => *p as *mut c_void,
    }
}

/// The unit tab's C++ parts (its shell, `EESEUnit`; NULL for the other tabs).
pub fn ee_screens_segr_parts(g: *const EeScreensSeGroup) -> *mut c_void {
    get_group(g as usize).map_or(core::ptr::null_mut(), |g| g.parts as *mut c_void)
}

/// The group's slot `slot` (`EE_SCREENS_SEFM_GROUP_*`: `Draw`'s `p` the dirty `GERectangle`, `MouseMove` at `x`,
/// `y`): the tab's member when its class overrode the slot, else nothing (the base's empty slot).
pub fn ee_screens_segr_call(g: *const EeScreensSeGroup, slot: i32, x: f32, y: f32, p: *mut c_void) {
    let Some(group) = get_group(g as usize) else { return };
    if !overrides(group.tab, slot) {
        return;
    }
    let obj = group.obj.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let null = core::ptr::null_mut();
    match (group.tab, obj) {
        (TAB_MAP, TabObj::Map(t)) => ee_screens_semp_call(&t, EE_SCREENS_SEMP_ENTER, 0),
        (TAB_ELEVATION, TabObj::Elevation(t)) => {
            let what =
                if slot == EE_SCREENS_SEFM_GROUP_UPDATE { EE_SCREENS_SEEL_UPDATE } else { EE_SCREENS_SEEL_MOUSE_MOVE };
            ee_screens_seel_call(&t, what, x, y);
        }
        (TAB_TERRAIN, TabObj::Terrain(t)) => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_UPDATE => EE_SCREENS_SETN_UPDATE,
                EE_SCREENS_SEFM_GROUP_LEAVE => EE_SCREENS_SETN_LEAVE,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SETN_ENTER,
                _ => EE_SCREENS_SETN_MOUSE_MOVE,
            };
            ee_screens_setn_call(&t, what, null, x, y);
        }
        (TAB_UNITS, TabObj::Raw(raw)) if raw != 0 => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_UPDATE => EE_SCREENS_SEUN_UPDATE,
                EE_SCREENS_SEFM_GROUP_LEAVE => EE_SCREENS_SEUN_LEAVE,
                EE_SCREENS_SEFM_GROUP_DRAW => EE_SCREENS_SEUN_DRAW,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SEUN_ENTER,
                EE_SCREENS_SEFM_GROUP_MOUSE_MOVE => EE_SCREENS_SEUN_MOUSE_MOVE,
                _ => EE_SCREENS_SEUN_UPDATE_KEYS,
            };
            unsafe { ee_screens_seun_call(raw as *const _, what, 0, x, y, p) };
        }
        (TAB_TRIGGERS, TabObj::Raw(raw)) if raw != 0 => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_UPDATE => EE_SCREENS_SETS_UPDATE,
                EE_SCREENS_SEFM_GROUP_LEAVE => EE_SCREENS_SETS_LEAVE,
                EE_SCREENS_SEFM_GROUP_DRAW => EE_SCREENS_SETS_DRAW,
                EE_SCREENS_SEFM_GROUP_DISABLE => EE_SCREENS_SETS_DISABLE,
                EE_SCREENS_SEFM_GROUP_LOAD => EE_SCREENS_SETS_SHOW_SELECTION,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SETS_ENTER,
                EE_SCREENS_SEFM_GROUP_STORE => EE_SCREENS_SETS_STORE_ENTRY,
                EE_SCREENS_SEFM_GROUP_ENABLE => EE_SCREENS_SETS_ENABLE,
                EE_SCREENS_SEFM_GROUP_MOUSE_MOVE => EE_SCREENS_SETS_MOUSE_MOVE,
                _ => EE_SCREENS_SETS_UPDATE_KEYS,
            };
            unsafe { ee_screens_sets_call(raw as *const _, what, 0, x, y, p) };
        }
        (TAB_PLAYERS, TabObj::Raw(raw)) if raw != 0 => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_LEAVE => EE_SCREENS_SEPL_LEAVE,
                EE_SCREENS_SEFM_GROUP_LOAD => EE_SCREENS_SEPL_LOAD,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SEPL_ENTER,
                _ => EE_SCREENS_SEPL_STORE,
            };
            unsafe { ee_screens_sepl_call(raw as *const _, what, 0, 0) };
        }
        (TAB_INSTRUCTIONS, TabObj::Raw(raw)) if raw != 0 => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_LOAD => EE_SCREENS_SEIN_LOAD,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SEIN_ENTER,
                // (Leave is Store)
                _ => EE_SCREENS_SEIN_STORE,
            };
            unsafe { ee_screens_sein_call(raw as *const _, what) };
        }
        _ => {}
    }
}
