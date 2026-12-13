//! The active unit lists' C ABI (rust/sim/app.h), called by EEWorld.cpp, EEPWorldHelper.cpp, EEPhysics.cpp and
//! EESim.cpp: the process's lists ([`Lists::world`]).

use std::cell::RefCell;

use super::active::Lists;

/// [`ee_app_active_activate`] operating directly on `world`.
pub fn activate_in(world: &mut crate::World, id: u32) -> bool {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).activate(id)
}

/// `ActivateUnit` after its checks -> true when queued (take a reference).
pub fn ee_app_active_activate(id: u32) -> bool {
    Lists::world().activate(id)
}

/// [`ee_app_active_deactivate`] operating directly on `world`.
pub fn deactivate_in(world: &mut crate::World, id: u32) -> bool {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).deactivate(id)
}

/// `DeactivateUnit` for a unit with an id -> true when queued (take a reference; a born unit's reference moves).
pub fn ee_app_active_deactivate(id: u32) -> bool {
    Lists::world().deactivate(id)
}

/// [`ee_app_active_start`] operating directly on `world`.
pub fn start_in(world: &mut crate::World, id: u32) {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).start(id);
}

/// A unit stepped from now (two references taken by the caller).
pub fn ee_app_active_start(id: u32) {
    Lists::world().start(id)
}

/// [`active_list`] operating directly on `world` (`list_index`: 0 stepped, 1 activation, 2 deactivation).
pub fn active_list_in(world: &crate::World, list_index: u32) -> Vec<u32> {
    match list_index {
        0 => world.update_order.ids().to_vec(),
        1 => world.active_lists.activate.clone(),
        _ => world.active_lists.deactivate.clone(),
    }
}

/// The list `list` (0 stepped, 1 activation, 2 deactivation).
pub fn active_list(list: u32) -> Vec<u32> {
    Lists::world().list(list)
}

/// The list `which` (0 stepped, 1 activation, 2 deactivation) into `out` -> its length.
pub fn ee_app_active_list(which: u32, out: &mut [u32]) -> usize {
    let ids = Lists::world().list(which);
    for (dst, &id) in out.iter_mut().zip(ids.iter()) {
        *dst = id;
    }
    ids.len()
}

/// [`active_set_list`] operating directly on `world`.
pub fn active_set_list_in(world: &mut crate::World, list: u32, ids: &[u32]) {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).set_list(list, ids);
}

/// The list `list` replaced by `ids`.
pub fn active_set_list(list: u32, ids: &[u32]) {
    Lists::world().set_list(list, ids)
}

/// [`ee_app_active_set`] operating directly on `world`.
pub fn set_active_in(world: &mut crate::World, id: u32, on: bool) {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).set_active(id, on);
}

/// A unit put in the stepped set or taken out of it.
pub fn ee_app_active_set(id: u32, on: bool) {
    Lists::world().set_active(id, on)
}

/// [`ee_app_active_at`] operating directly on `world` (`list_index`: 0 stepped, 1 activation, 2 deactivation).
pub fn active_at_in(world: &crate::World, list_index: u32, index: usize) -> u32 {
    let opt = match list_index {
        0 => world.update_order.ids().get(index).copied(),
        1 => world.active_lists.activate.get(index).copied(),
        _ => world.active_lists.deactivate.get(index).copied(),
    };
    opt.unwrap_or(u32::MAX)
}

/// The list `which`'s id at `index` (0xffffffff past its end: the tick's step by index).
pub fn ee_app_active_at(which: u32, index: usize) -> u32 {
    Lists::world().at(which, index).unwrap_or(u32::MAX)
}
