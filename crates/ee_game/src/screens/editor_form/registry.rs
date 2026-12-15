//! Registered editor models outlive any synchronous callback that borrowed them.

use super::EditorForm;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) struct EditorRegistry(Mutex<State>);

struct State {
    by_form: BTreeMap<usize, Arc<EditorForm>>,
    current: Option<Arc<EditorForm>>,
}

impl EditorRegistry {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(State { by_form: BTreeMap::new(), current: None }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn register(
        &self,
        shell: usize,
        #[cfg(not(test))] owner: &'static crate::sim_world::WorldCell,
        session: Arc<ee_sim::world::game_hooks::SharedWorld>,
    ) -> Arc<EditorForm> {
        let editor = Arc::new(EditorForm::new(
            shell,
            #[cfg(not(test))]
            owner,
            session,
        ));
        let mut state = self.state();
        state.by_form.insert(shell, editor.clone());
        state.current = Some(editor.clone());
        editor
    }

    pub(crate) fn current(&self) -> Option<Arc<EditorForm>> {
        self.state().current.clone()
    }

    /// Editor commands with a form key target its own tabs. Global commands
    /// use the current editor while the world stack is still opening it.
    pub(crate) fn tab_group(&self, shell: usize, tab: u32) -> usize {
        let state = self.state();
        let editor = if shell == 0 { state.current.as_ref() } else { state.by_form.get(&shell) };
        editor.map_or(0, |form| form.get(super::EE_SCREENS_SEFM_GROUP + tab))
    }

    /// Hold the lock for a snapshot so destruction cannot change its source.
    pub(crate) fn read<T>(&self, shell: usize, read: impl FnOnce(&EditorForm) -> T) -> Option<T> {
        let state = self.state();
        Some(read(state.by_form.get(&shell)?))
    }

    /// A lifecycle or input callback can switch tabs and reenter the registry.
    pub(crate) fn dispatch<T>(&self, shell: usize, callback: impl FnOnce(&EditorForm) -> T) -> Option<T> {
        let editor = self.state().by_form.get(&shell)?.clone();
        Some(callback(&editor))
    }

    /// Stop new dispatch before releasing actions. Release callbacks still need
    /// the current editor and can install another one before returning.
    pub(crate) fn destroy(&self, shell: usize, release: impl FnOnce(&EditorForm)) -> Option<()> {
        let editor = self.state().by_form.remove(&shell)?;
        release(&editor);
        let mut state = self.state();
        if state.current.as_ref().is_some_and(|current| Arc::ptr_eq(current, &editor)) {
            state.current = None;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_commands_never_fall_through_to_another_editors_tab() {
        let registry = EditorRegistry::new();
        let slot = super::super::EE_SCREENS_SEFM_GROUP + 1;
        registry.register(12, Default::default()).set(slot, 71);
        registry.register(13, Default::default()).set(slot, 83);
        assert_eq!(registry.tab_group(12, 1), 71);
        assert_eq!(registry.tab_group(0, 1), 83);
        registry.destroy(12, |_| {}).unwrap();
        assert_eq!(registry.tab_group(12, 1), 0);
        assert_eq!(registry.tab_group(13, 1), 83);
    }

    #[test]
    fn replacing_an_editor_during_release_preserves_the_replacement_and_running_callback() {
        let registry = EditorRegistry::new();
        let session = Arc::new(ee_sim::world::game_hooks::SharedWorld::default());
        let old = Arc::downgrade(&registry.register(12, session.clone()));
        registry
            .dispatch(12, |editor| {
                registry
                    .destroy(12, |released| {
                        assert!(core::ptr::eq(editor, released));
                        assert_eq!(registry.read(12, EditorForm::shell), None);
                        assert!(Arc::ptr_eq(&old.upgrade().unwrap(), &registry.current().unwrap()));
                        registry.register(12, Default::default());
                    })
                    .unwrap();
                assert!(core::ptr::eq(editor, old.upgrade().unwrap().as_ref()));
                assert!(Arc::ptr_eq(&editor.session, &session));
                assert!(!Arc::ptr_eq(&registry.current().unwrap().session, &session));
                assert_eq!(registry.read(12, EditorForm::shell), Some(12));
            })
            .unwrap();
        assert!(old.upgrade().is_none());
        assert_eq!(registry.current().unwrap().shell(), 12);
        registry.destroy(12, |_| {}).unwrap();
        assert!(registry.current().is_none());
        assert_eq!(registry.destroy(12, |_| panic!("released twice")), None);
    }
}
