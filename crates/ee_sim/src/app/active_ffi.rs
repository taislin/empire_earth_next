//! The active unit lists' C ABI (rust/sim/app.h), called by EEWorld.cpp, EEPWorldHelper.cpp, EEPhysics.cpp and
//! EESim.cpp: the process's lists ([`Lists::world`]).

use super::active::Lists;

/// `ActivateUnit` after its checks -> true when queued (take a reference).
pub fn ee_app_active_activate(id: u32) -> bool {
    Lists::world().activate(id)
}

/// `DeactivateUnit` for a unit with an id -> true when queued (take a reference; a born unit's reference moves).
pub fn ee_app_active_deactivate(id: u32) -> bool {
    Lists::world().deactivate(id)
}

/// A unit stepped from now (two references taken by the caller).
pub fn ee_app_active_start(id: u32) {
    Lists::world().start(id)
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

/// The list `list` replaced by `ids`.
pub fn active_set_list(list: u32, ids: &[u32]) {
    Lists::world().set_list(list, ids)
}

/// A unit put in the stepped set or taken out of it.
pub fn ee_app_active_set(id: u32, on: bool) {
    Lists::world().set_active(id, on)
}

/// The list `which`'s id at `index` (0xffffffff past its end: the tick's step by index).
pub fn ee_app_active_at(which: u32, index: usize) -> u32 {
    Lists::world().at(which, index).unwrap_or(u32::MAX)
}
