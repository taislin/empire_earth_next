//! Plain screen state. Each static fixes the type at the declaration site.
//! Handle lifetimes still belong to the UI flow that created the object.
use ee_base::fs::path_obj::EeFsPath;
use std::sync::atomic::{AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;

pub(crate) struct Handle(AtomicUsize);
impl Handle {
    const fn new() -> Self {
        Self(AtomicUsize::new(0))
    }
    pub(crate) fn get(&self) -> usize {
        self.0.load(Ordering::Acquire)
    }
    pub(crate) fn set(&self, value: usize) {
        self.0.store(value, Ordering::Release);
    }
    pub(crate) fn take(&self) -> usize {
        self.0.swap(0, Ordering::AcqRel)
    }
}
macro_rules! handles {
    ($($name:ident),* $(,)?) => {$(pub(crate) static $name: Handle = Handle::new();)*};
}
handles!(
    LOBBY_FILE,
    LOBBY_HEADER,
    LOBBY_COPY,
    CAMPAIGN_EDITOR_SPEC,
    CAMPAIGN_EDITOR_FILE,
    SHIM_PROTOCOL,
    PGS_PROTOCOL,
    ADAPTERS_PROTOCOL,
    LL_CHECK,
    DEBUG_SOUND,
    DSU_UNIT
);
pub(crate) static CEM_BYTE: AtomicU8 = AtomicU8::new(0);
pub(crate) static LOBBY_START_TIME: AtomicU32 = AtomicU32::new(0);
pub(crate) static SERVER: Mutex<([u8; 32], [u8; 20])> = Mutex::new(([0; 32], [0; 20]));

// Reset and the picker enumerate synchronously on the UI thread. Keep
// the paths on that thread with their result lists and drop the copied
// directory specs at the end of each enumeration.
thread_local! {
    static EDITOR_PATHS: std::cell::RefCell<[EeFsPath; 2]> = Default::default();
    static PICKER_PATH: std::cell::RefCell<EeFsPath> = Default::default();
}

pub(crate) fn with_campaign_path<R>(index: u32, f: impl FnOnce(&mut EeFsPath) -> R) -> R {
    EDITOR_PATHS.with_borrow_mut(|paths| f(&mut paths[index.min(1) as usize]))
}

pub(crate) fn with_picker_path<R>(f: impl FnOnce(&mut EeFsPath) -> R) -> R {
    PICKER_PATH.with_borrow_mut(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_scenario_and_picker_directories_are_independent() {
        let directory = ee_base::fs::spec::TempSpec::startup();
        with_campaign_path(1, |path| path.add_directory(&directory.0, true));
        assert_eq!(with_campaign_path(0, |path| path.directory_count()), 0);
        assert_eq!(with_picker_path(|path| path.directory_count()), 0);
        assert_eq!(with_campaign_path(u32::MAX, |path| path.directory_count()), 1);
        with_campaign_path(1, |path| *path = EeFsPath::default());
        assert_eq!(with_campaign_path(1, |path| path.directory_count()), 0);
    }

    #[test]
    fn transferring_a_handle_clears_only_its_own_slot() {
        let a = Handle::new();
        let b = Handle::new();
        assert_eq!(a.get(), 0);
        a.set(10);
        b.set(11);
        assert_eq!(a.take(), 10);
        assert_eq!(a.take(), 0);
        assert_eq!(b.get(), 11);
    }
}
