//! Scenario editor groups retain shared tabs. A group token identifies the
//! active tab, and dispatch clones it before calling reentrant host code.

use core::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use super::mouse_modes::UnitPartsOwner;
use crate::screens::editor_elevation::*;
use crate::screens::editor_elevation_ffi::*;
use crate::screens::editor_form::*;
use crate::screens::editor_groups::*;
use crate::screens::editor_instructions_ffi;
use crate::screens::editor_map::*;
use crate::screens::editor_map_ffi::*;
use crate::screens::editor_terrain::*;
use crate::screens::editor_terrain_ffi::*;
use crate::screens::editor_tscreen_ffi::*;
use crate::screens::editor_unit::UnitTab;
use crate::screens::editor_unit_ffi::*;
use crate::screens::{editor_players::Players, editor_players_ffi};

enum TabObj {
    Map(Arc<MapTab>),
    Instructions(super::editor_form::SharedEditorModel),
    Elevation(Arc<ElevationTab>),
    Terrain(Arc<TerrainTab>),
    Units(Arc<UnitTab>),
    Players(Arc<Players>),
    Triggers(Arc<TriggerPages>),
}

struct GroupState {
    tab: u32,
    // Registration precedes construction. Reentrant reads during setup see no tab.
    obj: OnceLock<TabObj>,
    // Drop after the tab itself, outside the GROUPS lock.
    parts: Option<UnitPartsOwner>,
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
    match group.obj.get()? {
        TabObj::Map(t) => Some(t.clone()),
        _ => None,
    }
}

/// Elevation actions re-anchor the current stroke after the map height changes.
pub(crate) fn store_mouse_tile() {
    let Some(group) = get_group(TAB_ELEVATION as usize + 1) else { return };
    if let Some(TabObj::Elevation(t)) = group.obj.get() {
        t.canvas.store_mouse_tile();
    }
}

/// Returns the active [`TerrainTab`] for group or tab token `g`, if present.
pub fn terrain_tab(g: usize) -> Option<Arc<TerrainTab>> {
    let group = get_group(g)?;
    match group.obj.get()? {
        TabObj::Terrain(t) => Some(t.clone()),
        _ => None,
    }
}

/// Clone the tab before dispatch. Build and cancellation callbacks can reenter
/// the registry, and the form may already be gone when a queued update arrives.
pub(crate) fn unit_tab(g: usize) -> Option<Arc<UnitTab>> {
    let group = get_group(g)?;
    match group.obj.get()? {
        TabObj::Units(t) => Some(t.clone()),
        _ => None,
    }
}

/// Return a shared tab without retaining the registry lock across a callback.
pub(crate) fn players_tab(g: usize) -> Option<Arc<Players>> {
    let group = get_group(g)?;
    match group.obj.get()? {
        TabObj::Players(t) => Some(t.clone()),
        _ => None,
    }
}

/// Keep all detail pages alive during trigger dispatch and release the
/// group registry before entering any of the five page callbacks.
pub(crate) fn trigger_tab(g: usize) -> Option<Arc<TriggerPages>> {
    let group = get_group(g)?;
    match group.obj.get()? {
        TabObj::Triggers(t) => Some(t.clone()),
        _ => None,
    }
}

/// Register a tab, then construct its model without retaining the registry lock.
pub(crate) fn create(tab: u32, form: *mut c_void, parts: *mut c_void, index: &mut u32) -> usize {
    let idx = tab as usize;
    if idx >= TAB_COUNT {
        return 0;
    }
    let id = idx + 1;
    let group = Arc::new(GroupState {
        tab,
        obj: OnceLock::new(),
        parts: (tab == TAB_UNITS).then(|| UnitPartsOwner::take(parts as usize)),
    });
    // Dropping the previous group's trigger pages can call back into the registry.
    let previous = GROUPS.lock().unwrap_or_else(|e| e.into_inner())[idx].replace(group.clone());
    if let Some(TabObj::Units(t)) = previous.as_ref().and_then(|old| old.obj.get()) {
        t.session.editor.hover.unregister(&t.under_mouse);
    }
    drop(previous);

    let obj = match tab {
        TAB_MAP => TabObj::Map(ee_screens_semp_new(form, index)),
        TAB_ELEVATION => TabObj::Elevation(ee_screens_seel_new(form, index)),
        TAB_TERRAIN => TabObj::Terrain(ee_screens_setn_new(form, index)),
        TAB_UNITS => TabObj::Units(ee_screens_seun_new(parts as usize, form as usize, index)),
        TAB_TRIGGERS => TabObj::Triggers(Arc::new(TriggerPages::new(form, index))),
        TAB_PLAYERS => TabObj::Players(editor_players_ffi::create(form as usize, index)),
        TAB_INSTRUCTIONS => TabObj::Instructions(editor_instructions_ffi::create(form as usize, index)),
        _ => unreachable!("validated scenario editor tab index"),
    };
    // Only this constructor can initialize this particular group.
    let _ = group.obj.set(obj);
    if let Some(TabObj::Units(t)) = group.obj.get() {
        // The constructor can reenter and replace or remove this group.
        let shared = &t.session;
        let groups = GROUPS.lock().unwrap_or_else(|e| e.into_inner());
        if groups[idx].as_ref().is_some_and(|current| Arc::ptr_eq(current, &group)) {
            shared.editor.hover.register(&t.under_mouse);
        }
    }
    id
}

/// Unregister before callbacks. The last GroupState owner releases the tools.
pub(crate) fn remove(g: usize) {
    let Some(idx) = group_slot(g) else { return };
    let group = GROUPS.lock().unwrap_or_else(|e| e.into_inner())[idx].take();
    let Some(group) = group else { return };
    match group.obj.get() {
        Some(TabObj::Elevation(t)) => t.canvas.cancel(),
        Some(TabObj::Terrain(t)) => t.canvas.cancel(),
        Some(TabObj::Units(t)) => {
            t.session.editor.hover.unregister(&t.under_mouse);
            ee_screens_seun_free(t)
        }
        _ => {}
    }
}

/// Resolve a one-based group token, returning zero while the tab is still being made.
pub(crate) fn initialized(g: usize) -> usize {
    let Some(group) = get_group(g) else { return 0 };
    if group.obj.get().is_some() {
        g
    } else {
        0
    }
}

/// The Units placement tools for the scripted editor.
pub(crate) fn unit_parts(g: usize) -> usize {
    get_group(g).and_then(|group| group.parts.as_ref().map(UnitPartsOwner::id)).unwrap_or_default()
}

pub(crate) fn dispatch(g: usize, slot: i32, x: f32, y: f32) {
    let Some(group) = get_group(g) else { return };
    if !overrides(group.tab, slot) {
        return;
    }
    let Some(obj) = group.obj.get() else { return };
    match obj {
        TabObj::Map(t) => refresh_files(t),
        TabObj::Elevation(t) if slot == EE_SCREENS_SEFM_GROUP_LEAVE => t.canvas.cancel(),
        TabObj::Elevation(t) => {
            let what =
                if slot == EE_SCREENS_SEFM_GROUP_UPDATE { EE_SCREENS_SEEL_UPDATE } else { EE_SCREENS_SEEL_MOUSE_MOVE };
            ee_screens_seel_call(t, what, x, y);
        }
        TabObj::Terrain(t) => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_UPDATE => EE_SCREENS_SETN_UPDATE,
                EE_SCREENS_SEFM_GROUP_LEAVE => EE_SCREENS_SETN_LEAVE,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SETN_ENTER,
                _ => EE_SCREENS_SETN_MOUSE_MOVE,
            };
            ee_screens_setn_call(t, what, x, y);
        }
        TabObj::Units(t) => {
            let event = match slot {
                EE_SCREENS_SEFM_GROUP_UPDATE => UnitEvent::Update,
                EE_SCREENS_SEFM_GROUP_LEAVE => UnitEvent::Leave,
                EE_SCREENS_SEFM_GROUP_ENTER => UnitEvent::Enter,
                EE_SCREENS_SEFM_GROUP_MOUSE_MOVE => UnitEvent::MouseMove([x, y]),
                _ => UnitEvent::UpdateKeys,
            };
            dispatch_unit(t, event);
        }
        TabObj::Triggers(tab) => {
            let what = match slot {
                EE_SCREENS_SEFM_GROUP_UPDATE => EE_SCREENS_SETS_UPDATE,
                EE_SCREENS_SEFM_GROUP_LEAVE => EE_SCREENS_SETS_LEAVE,
                EE_SCREENS_SEFM_GROUP_DISABLE => EE_SCREENS_SETS_DISABLE,
                EE_SCREENS_SEFM_GROUP_LOAD => EE_SCREENS_SETS_SHOW_SELECTION,
                EE_SCREENS_SEFM_GROUP_ENTER => EE_SCREENS_SETS_ENTER,
                EE_SCREENS_SEFM_GROUP_STORE => EE_SCREENS_SETS_STORE_ENTRY,
                EE_SCREENS_SEFM_GROUP_ENABLE => EE_SCREENS_SETS_ENABLE,
                EE_SCREENS_SEFM_GROUP_MOUSE_MOVE => EE_SCREENS_SETS_MOUSE_MOVE,
                _ => EE_SCREENS_SETS_UPDATE_KEYS,
            };
            tab.call(what, 0, x, y);
        }
        TabObj::Players(tab) => {
            let h = &mut editor_players_ffi::Host;
            match slot {
                EE_SCREENS_SEFM_GROUP_LEAVE => tab.leave(h),
                EE_SCREENS_SEFM_GROUP_LOAD => tab.load(h),
                EE_SCREENS_SEFM_GROUP_ENTER => tab.enter(h),
                _ => tab.store(h),
            }
        }
        TabObj::Instructions(model) => editor_instructions_ffi::call(model, slot),
    }
}
