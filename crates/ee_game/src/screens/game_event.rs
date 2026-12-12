//! Game-owned events for keyboard bindings and queued editor actions.
use core::{any::Any, ffi::c_void};
use std::sync::Arc;

/// A reference-counted event. Keep the two diagnostic words readable by
/// presentation_bridge.c even after replacing native control dispatch.
#[repr(C)]
pub(crate) struct Record {
    ref_kind: usize,
    count: u32,
    reserved: [u32; 2],
    kind: u32,
    code: u32,
    handler: Arc<dyn Event>,
}

pub(crate) trait Event: Any + Send + Sync + core::fmt::Debug {
    /// # Safety
    /// The caller supplies live form and entity pointers, or null where allowed.
    unsafe fn process(&self, form: *mut c_void, entity: *mut c_void) -> i32;
}

impl Record {
    pub(crate) fn handler<T: Event>(&self) -> Option<&T> {
        (self.handler.as_ref() as &dyn Any).downcast_ref()
    }
}

unsafe fn drop_rust_event(object: *mut c_void) {
    // SAFETY: the reference counter releases this allocation exactly once.
    unsafe { drop(Box::from_raw(object.cast::<Record>())) };
}

/// Allocate a reference-counted event. The kind and code are exposed to the
/// presentation harness. Dispatch uses the handler itself.
pub(crate) fn event_new(kind: u32, code: u32, handler: impl Event) -> *mut c_void {
    const _: () = assert!(core::mem::offset_of!(Record, kind) == 0x14);
    const _: () = assert!(core::mem::offset_of!(Record, code) == 0x18);
    // SAFETY: `drop_rust_event` deletes a `Record`
    let ref_kind = unsafe {
        ee_base::util::refcount::ee_ref_kind_rust(ee_base::util::refcount::EeRefKind::UiEventRust, drop_rust_event)
    };
    Box::into_raw(Box::new(Record { ref_kind, count: 1, reserved: [0; 2], kind, code, handler: Arc::new(handler) }))
        as *mut c_void
}

/// Process an event on a form, with its originating entity when available.
///
/// # Safety
/// `rec` a live event's record; `form` and `entity` the event's form and control (or NULL).
pub(crate) unsafe fn process(rec: *mut c_void, form: *mut c_void, entity: *mut c_void) -> i32 {
    // The callback may release the final control reference or replace the event.
    // SAFETY: rec is live on entry. No access to rec occurs after cloning.
    let handler = unsafe { Arc::clone(&(*rec.cast::<Record>()).handler) };
    // SAFETY: the caller supplies the event's form and entity.
    unsafe { handler.process(form, entity) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default, Debug)]
    struct Probe(Arc<std::sync::atomic::AtomicBool>);

    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl Event for Probe {
        unsafe fn process(&self, form: *mut c_void, _: *mut c_void) -> i32 {
            // SAFETY: this test passes the event's sole reference in the form argument.
            unsafe { ee_base::util::refcount::release(form) };
            assert!(!self.0.load(std::sync::atomic::Ordering::SeqCst));
            73
        }
    }

    #[test]
    fn callback_survives_release_of_the_last_control_reference() {
        let probe = Probe::default();
        let dropped = Arc::clone(&probe.0);
        let event = event_new(3, 42, probe);
        let fields = event.cast::<Record>();
        // SAFETY: the reference stays live until process releases it.
        unsafe {
            assert_eq!(((*fields).kind, (*fields).code), (3, 42));
            assert!((*fields).handler::<Probe>().is_some());
            assert_eq!(process(event, event, core::ptr::null_mut()), 73);
        }
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
    }
}

/// Bindings retain the events they can fire, independently of the active form.
pub(crate) mod shortcuts {
    use crate::screens::obj_direct;
    use crate::screens::{
        hotkeyobj::{self, EeUiHotKey, HotKeyHost},
        shortcut_table::{Event, EventCall},
    };
    use core::{ffi::c_void, ptr};
    use ee_base::input::hotkey::HotKey;

    #[derive(Debug)]
    struct Bindings;

    impl HotKeyHost for Bindings {
        fn event_call(&self, _: HotKey, event: Event, call: EventCall) {
            match call {
                EventCall::Reference => obj_direct::ref_reference(event),
                EventCall::Dereference => obj_direct::ref_release(event),
                EventCall::Initialize | EventCall::Uninitialize => {}
            }
        }

        fn process(&self, key: HotKey, event: Event) {
            let form = hotkeyobj::hotkey(key).map_or(ptr::null_mut(), |k| ptr::with_exposed_provenance_mut(k.form()));
            // SAFETY: the binding owns the event. The key is its opaque handle.
            unsafe { super::process(event as *mut c_void, form, ptr::without_provenance_mut(key.0)) };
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
            unsafe fn process(&self, form: *mut c_void, entity: *mut c_void) -> i32 {
                assert_eq!(form.addr(), 0x50);
                EeUiHotKey::destroy(HotKey(entity.addr()));
                assert_eq!(Arc::strong_count(&self.0), 2);
                0
            }
        }

        let probe = Arc::new(());
        let event = super::event_new(3, 42, RemoveSelf(Arc::clone(&probe))) as usize;
        let source = new();
        hotkeyobj::hotkey(source).unwrap().set_event(HotKeyEvent::JustPressed, event);
        obj_direct::ref_release(event);
        let bound = copy(0x50, source);
        EeUiHotKey::destroy(source);
        assert_eq!(Arc::strong_count(&probe), 2);
        Bindings.process(bound, event);
        assert!(hotkeyobj::hotkey(bound).is_none());
        assert_eq!(Arc::strong_count(&probe), 1);
    }
}
