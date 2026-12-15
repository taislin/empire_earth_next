//! The renderer keeps a pointer to a slot containing its GE manager. The slot
//! lives at a stable address until the last operation has released the owner.
//! Never hold the publication lock across a renderer or filesystem callback.

use ee_base::fs::{spec::EeFsSpec, status};
use ee_render::ge::texobj::{self, EeGeTextureDescription, EeGeTextureManager};
use std::{
    ffi::{c_void, CStr},
    ptr,
    sync::{
        atomic::{AtomicPtr, Ordering},
        Arc, Mutex,
    },
};

static LIVE: Mutex<Option<Arc<Manager>>> = Mutex::new(None);

pub(super) struct Manager {
    // The screen and GE texture callbacks read this pointer-sized slot, not
    // the Manager record. It is initialized once, before publication.
    slot: AtomicPtr<EeGeTextureManager>,
    access: Mutex<()>,
}

impl Manager {
    fn new() -> Arc<Self> {
        let manager = Arc::new(Self { slot: AtomicPtr::new(ptr::null_mut()), access: Mutex::new(()) });
        let _path = super::startup::DATA_PATH_ACCESS.lock().unwrap();
        // SAFETY: the address is stable for the lifetime of the manager and
        // GE takes its own reference to the startup path, if present.
        let renderer = unsafe {
            ee_render::ge::game_hosts::ee_ge_game_texman_new(manager.address(), super::globals::get!(gDataPath))
        };
        manager.slot.store(renderer, Ordering::Release);
        manager
    }

    pub(super) fn address(&self) -> *mut c_void {
        self.slot.as_ptr().cast()
    }

    /// A screen can only search its own live manager. Never interpret a
    /// supplied integer as a pointer, even if no manager is installed.
    fn lookup(&self, screen_manager: usize, name: &CStr) -> (i32, *mut EeFsSpec) {
        let mut spec = ptr::null_mut();
        if screen_manager != self.address() as usize {
            return (status::NOT_FOUND, spec);
        }
        let result = self.apply(Update::Find(name, &mut spec));
        (result, spec)
    }

    fn apply(&self, update: Update<'_>) -> i32 {
        let _access = self.access.lock().unwrap();
        // GE reads archives directly, through the retained path's cursor.
        // Coordinate those reads with archive additions and path replacement.
        let _path = match &update {
            Update::Find(..) | Update::Path | Update::Load(..) | Update::Reload(..) | Update::Refresh => {
                Some(super::startup::DATA_PATH_ACCESS.lock().unwrap())
            }
            Update::Clear | Update::Filter(_) | Update::Dump(_) => None,
        };
        let manager = self.slot.load(Ordering::Acquire);
        // SAFETY: this borrow retains the owner, whose slot is never replaced.
        // Calls that mutate the cache or change its path are serialized.
        // File names and descriptions remain borrowed through each call.
        unsafe {
            match update {
                Update::Dump(file) => {
                    texobj::ee_ge_texman_dump(manager, ptr::from_mut(file).cast());
                    status::OK
                }
                Update::Clear => texobj::ee_ge_texman_remove_all(manager),
                Update::Refresh => texobj::ee_ge_texman_refresh_all(manager),
                Update::Filter(mode) => {
                    texobj::ee_ge_texman_update_mip_filter(manager, mode);
                    status::OK
                }
                Update::Path => {
                    texobj::ee_ge_texman_set_path(manager, super::globals::get!(gDataPath));
                    status::OK
                }
                Update::Load(name, desc, texture) => {
                    *texture = texobj::ee_ge_texman_load(manager, name.as_ptr(), desc);
                    status::OK
                }
                Update::Reload(name, desc) => texobj::ee_ge_texman_reload(manager, name.as_ptr(), desc),
                Update::Find(name, spec) => {
                    let path = (*manager).texture_path();
                    if path.is_null() {
                        return status::NOT_FOUND;
                    }
                    match ee_base::fs::path_obj::path_find_file_status(path, name) {
                        Ok(found) => {
                            *spec = found.into_raw();
                            status::OK
                        }
                        Err(status) => status,
                    }
                }
            }
        }
    }

    pub(super) fn dump(&self, file: &mut EeFsSpec) {
        self.apply(Update::Dump(file));
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        let renderer = *self.slot.get_mut();
        if !renderer.is_null() {
            // SAFETY: only the last owner frees the renderer, while its slot
            // is still alive for the cache's release callbacks.
            unsafe { texobj::ee_ge_texman_free(renderer) };
        }
    }
}

pub(super) fn current() -> Option<Arc<Manager>> {
    LIVE.lock().unwrap().clone()
}

pub(super) fn start() {
    // A screen may retain the address until graphics shutdown. A repeated
    // startup must never replace the slot underneath that screen.
    if current().is_none() {
        let manager = Manager::new();
        let mut live = LIVE.lock().unwrap();
        if live.is_none() {
            *live = Some(manager);
        }
    }
}

pub(super) fn stop() {
    let previous = LIVE.lock().unwrap().take();
    drop(previous);
}

enum Update<'a> {
    Dump(&'a mut EeFsSpec),
    Clear,
    Refresh,
    Filter(u32),
    Path,
    Load(&'a CStr, &'a EeGeTextureDescription, &'a mut *mut c_void),
    Reload(&'a CStr, &'a EeGeTextureDescription),
    Find(&'a CStr, &'a mut *mut EeFsSpec),
}

pub(super) fn clear() {
    if let Some(manager) = current() {
        manager.apply(Update::Clear);
    }
}

pub(super) fn refresh() -> i32 {
    current().map_or(status::NOT_FOUND, |manager| manager.apply(Update::Refresh))
}

#[cfg(not(test))]
pub(crate) fn update_mip_filter(mode: u32) {
    if let Some(manager) = current() {
        manager.apply(Update::Filter(mode));
    }
}

pub(super) fn set_data_path() {
    if let Some(manager) = current() {
        manager.apply(Update::Path);
    }
}

pub(super) fn load(name: &CStr, desc: &EeGeTextureDescription) -> usize {
    let mut texture = ptr::null_mut();
    if let Some(manager) = current() {
        manager.apply(Update::Load(name, desc, &mut texture));
    }
    texture as usize
}

pub(super) fn reload(name: &CStr, desc: &EeGeTextureDescription) -> i32 {
    current().map_or(status::NOT_FOUND, |manager| manager.apply(Update::Reload(name, desc)))
}

#[cfg(not(test))]
pub(crate) fn find_file(screen_manager: usize, name: &CStr) -> (i32, *mut EeFsSpec) {
    current().map_or((status::NOT_FOUND, ptr::null_mut()), |manager| manager.lookup(screen_manager, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_cannot_use_another_managers_path() {
        let first = Manager::new();
        let other = Manager::new();
        let retained = first.clone();
        let address = first.address() as usize;
        drop(first);
        assert_eq!(retained.address() as usize, address);
        assert_eq!(other.lookup(address, c"missing"), (status::NOT_FOUND, ptr::null_mut()));
        assert_eq!(retained.lookup(0, c"missing"), (status::NOT_FOUND, ptr::null_mut()));
        assert_eq!(retained.lookup(address, c"missing"), (status::NOT_FOUND, ptr::null_mut()));
        assert_eq!(retained.apply(Update::Filter(2)), status::OK);
        assert_eq!(retained.apply(Update::Clear), status::OK);
    }
}
