//! Game-owned events for keyboard bindings and queued editor actions.
use core::any::Any;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Only the presentation bridge reads these words directly. Game code uses the
/// address as an opaque handle and resolves it before accessing an event.
#[repr(C)]
pub(crate) struct Record {
    reserved: [u8; 0x14],
    kind: u32,
    code: u32,
    handler: Box<dyn Event>,
}

const _: () = assert!(core::mem::offset_of!(Record, kind) == 0x14);
const _: () = assert!(core::mem::offset_of!(Record, code) == 0x18);

pub(crate) trait Event: Any + Send + Sync + core::fmt::Debug {
    fn process(&self, form: usize, entity: usize) -> i32;
}

impl Record {
    pub(crate) fn process(&self, form: usize, entity: usize) -> i32 {
        self.handler.process(form, entity)
    }

    pub(crate) fn handler<T: Event>(&self) -> Option<&T> {
        (self.handler.as_ref() as &dyn Any).downcast_ref()
    }

    #[cfg(test)]
    pub(crate) fn diagnostics(&self) -> (u32, u32) {
        (self.kind, self.code)
    }
}

/// Count the handles stored in editor jobs and shortcut slots separately
/// from in-flight callbacks. An event stops resolving as soon as its last
/// handle is released, even if one of its callbacks is still running.
struct Entry {
    owners: usize,
    record: Arc<Record>,
}
static EVENTS: Mutex<BTreeMap<usize, Entry>> = Mutex::new(BTreeMap::new());

pub(crate) fn event_new(kind: u32, code: u32, handler: impl Event) -> usize {
    let record = Arc::new(Record { reserved: [0; 0x14], kind, code, handler: Box::new(handler) });
    let handle = Arc::as_ptr(&record).expose_provenance();
    EVENTS.lock().unwrap_or_else(|e| e.into_inner()).insert(handle, Entry { owners: 1, record });
    handle
}

pub(crate) fn retain(handle: usize) {
    if let Some(entry) = EVENTS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&handle) {
        entry.owners = entry.owners.checked_add(1).expect("event reference count overflow");
    }
}

pub(crate) fn release(handle: usize) {
    let removed = {
        let mut events = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = events.get_mut(&handle) else { return };
        entry.owners -= 1;
        if entry.owners != 0 {
            return;
        }
        events.remove(&handle)
    };
    // Scenario cleanup may itself post or release an event.
    drop(removed);
}

pub(crate) fn lookup(handle: usize) -> Option<Arc<Record>> {
    EVENTS.lock().unwrap_or_else(|e| e.into_inner()).get(&handle).map(|e| Arc::clone(&e.record))
}

pub(crate) fn process(handle: usize, form: usize, entity: usize) -> i32 {
    // No registry guard survives into a callback, which may destroy the binding.
    lookup(handle).map_or(0, |event| event.process(form, entity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Debug)]
    struct Probe(Arc<AtomicBool>);

    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    impl Event for Probe {
        fn process(&self, form: usize, entity: usize) -> i32 {
            release(form);
            assert!(lookup(form).is_none());
            assert!(!self.0.load(Ordering::SeqCst));
            if entity != 0 {
                assert_eq!(process(entity, entity, 0), 73);
            }
            73
        }
    }

    #[test]
    fn callback_survives_release_of_the_last_control_reference() {
        let dropped = Arc::new(AtomicBool::new(false));
        let event = event_new(3, 42, Probe(Arc::clone(&dropped)));
        let fields = lookup(event).unwrap();
        assert_eq!(fields.diagnostics(), (3, 42));
        assert!(fields.handler::<Probe>().is_some());
        drop(fields);
        assert_eq!(process(event, event, 0), 73);
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[test]
    fn abandoned_ui_releases_queued_events_and_replacement_rejects_old_keys() {
        use crate::screens::ui_objects::EeScreensUserInterfaceFields;
        let ui = EeScreensUserInterfaceFields::default();
        let replacement = EeScreensUserInterfaceFields::default();
        let dropped = Arc::new(AtomicBool::new(false));
        let event = event_new(3, 1, Probe(Arc::clone(&dropped)));
        let a = ui.queue_event(event).unwrap();
        let b = ui.queue_event(event).unwrap();
        release(event);
        assert!(!dropped.load(Ordering::SeqCst));
        assert!(replacement.take_event(a).is_none());
        assert!(ui.take_event(a).is_some());
        assert!(ui.take_event(a).is_none());
        assert_ne!(a, b);
        assert!(!dropped.load(Ordering::SeqCst));
        drop(ui);
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[test]
    fn queued_owner_can_release_itself_and_dispatch_another_event() {
        let first = Arc::new(AtomicBool::new(false));
        let second = Arc::new(AtomicBool::new(false));
        let event = event_new(3, 1, Probe(Arc::clone(&first)));
        let nested = event_new(3, 2, Probe(Arc::clone(&second)));
        retain(event);
        release(event);
        assert_eq!(process(event, event, nested), 73);
        assert!(first.load(Ordering::SeqCst));
        assert!(second.load(Ordering::SeqCst));
        assert_eq!(process(0, 0, 0), 0);
    }
}

/// Bindings retain the events they can fire, independently of the active form.
pub(crate) mod shortcuts {
    use crate::screens::{
        hotkeyobj::{self, EeUiHotKey, HotKeyHost},
        shortcut_table::{Event, EventCall},
    };
    use ee_base::input::hotkey::HotKey;

    #[derive(Debug)]
    struct Bindings;

    impl HotKeyHost for Bindings {
        fn event_call(&self, _: HotKey, event: Event, call: EventCall) {
            match call {
                EventCall::Reference => super::retain(event),
                EventCall::Dereference => super::release(event),
                EventCall::Initialize | EventCall::Uninitialize => {}
            }
        }

        fn process(&self, key: HotKey, event: Event) {
            if let Some(binding) = hotkeyobj::hotkey(key) {
                super::process(event, binding.form(), key.0);
            }
        }
    }

    pub(crate) fn new() -> HotKey {
        EeUiHotKey::create(&Bindings)
    }

    #[cfg(not(test))]
    pub(crate) fn bind(form: usize, scan: ee_base::input::hotkey::ScanCode) -> HotKey {
        EeUiHotKey::create_bound(&Bindings, form, scan)
    }

    pub(crate) fn copy(form: usize, source: HotKey) -> HotKey {
        match hotkeyobj::hotkey(source) {
            Some(src) => EeUiHotKey::create_copy(&Bindings, &src, form),
            None => new(),
        }
    }

    #[cfg(not(test))]
    pub(crate) fn load(file: &mut ee_base::fs::CppFile) {
        hotkeyobj::create_all(file, &Bindings);
    }

    #[test]
    fn copied_shortcut_owns_its_event_and_can_remove_itself_while_firing() {
        use ee_base::input::hotkey::HotKeyEvent;
        use std::sync::Arc;

        #[derive(Debug)]
        struct RemoveSelf(Arc<()>);

        impl super::Event for RemoveSelf {
            fn process(&self, form: usize, entity: usize) -> i32 {
                assert_eq!(form, 0x50);
                EeUiHotKey::destroy(HotKey(entity));
                assert_eq!(Arc::strong_count(&self.0), 2);
                0
            }
        }

        let probe = Arc::new(());
        let event = super::event_new(3, 42, RemoveSelf(Arc::clone(&probe)));
        let source = new();
        hotkeyobj::hotkey(source).unwrap().set_event(HotKeyEvent::JustPressed, event);
        super::release(event);
        let bound = copy(0x50, source);
        EeUiHotKey::destroy(source);
        assert_eq!(Arc::strong_count(&probe), 2);
        Bindings.process(bound, event);
        assert!(hotkeyobj::hotkey(bound).is_none());
        assert_eq!(Arc::strong_count(&probe), 1);
    }
}
