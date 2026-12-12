//! Counted handles for the remaining network and host callbacks. The payload is an immutable
//! model value. Appending replaces the caller's handle and preserves any other owners.
use ee_won_core::text::WonText;
use ee_won_net::{rc, rckind};
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};

pub(crate) use ee_won_core::guistring::WCHAR as EE_WON_GSTR_WCHAR;

/// Shared prefix understood by ee_won_net::rc.
#[repr(C)]
struct Header {
    vtable: *const c_void,
    refs: AtomicI32,
    kind: u32,
}

#[repr(C)]
pub(crate) struct TextHandle {
    header: Header,
    pub(crate) value: WonText,
}

pub(crate) fn gstr_from_units(units: &[u32]) -> *mut TextHandle {
    let header = Header { vtable: std::ptr::null(), refs: AtomicI32::new(0), kind: rckind::EeWonRcKind::Text.raw() };
    // The host protocol carries a 16-bit unit count.
    let value = WonText::from_units(&units[..usize::from(units.len() as u16)]);
    Box::into_raw(Box::new(TextHandle { header, value }))
}

pub(crate) fn ee_won_gstr_empty() -> *mut TextHandle {
    static EMPTY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *EMPTY.get_or_init(|| {
        let text = gstr_from_units(&[]);
        // SAFETY: retain the shared empty value for the process.
        unsafe { gstr_ref(text) };
        text as usize
    }) as *mut TextHandle
}

/// # Safety
/// A null pointer or a live handle.
pub(crate) unsafe fn data_units(data: *const c_void) -> Vec<u32> {
    // SAFETY: the callback keeps the handle alive until the copy completes.
    unsafe { data.cast::<TextHandle>().as_ref() }.map_or_else(Vec::new, |t| t.value.units().to_vec())
}

/// # Safety
/// The caller owns or borrows a live handle.
pub(crate) unsafe fn gstr_ref(p: *const TextHandle) {
    // SAFETY: the count is in the shared prefix.
    unsafe { rc::add(p.cast_mut().cast()) };
}

/// # Safety
/// The caller gives up a reference or discards a newly constructed handle.
pub(crate) unsafe fn gstr_release(p: *const TextHandle) {
    // SAFETY: direct text calls also run before the network callbacks are bound.
    if unsafe { (*p).header.refs.fetch_sub(1, Ordering::AcqRel) } <= 1 {
        // SAFETY: last owner of the box allocated by gstr_from_units.
        unsafe { drop(Box::from_raw(p.cast_mut())) };
    }
}

/// # Safety
/// Called once by the network when a text or network object's final reference goes away.
pub(crate) unsafe extern "C" fn free(object: *mut c_void) {
    // SAFETY: all objects given to the network have the shared prefix.
    let kind = unsafe { (*object.cast::<Header>()).kind };
    if kind == rckind::EeWonRcKind::Text.raw() {
        // SAFETY: only text handles use zero.
        unsafe { drop(Box::from_raw(object.cast::<TextHandle>())) };
    } else if rckind::EeWonRcKind::is_net(kind) {
        // SAFETY: registered network object, last reference.
        unsafe { rckind::free_net(object, kind) };
    } else {
        debug_assert!(false, "unregistered lobby reference kind {kind}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lobbytext as text;

    #[test]
    fn appending_a_shared_value_to_itself_preserves_the_other_owner() {
        let mut slot = text::held_units(&[0x41, 0xd8]) as *mut TextHandle;
        let other = text::held(slot);
        // SAFETY: slot owns a live handle, and the second reference survives replacement.
        unsafe { text::append_text(&mut slot, other) };
        assert_eq!(text::units(slot as isize), [0x41, 0xd8, 0x41, 0xd8]);
        assert_eq!(text::units(other), [0x41, 0xd8]);
        text::release(other);
        text::release(slot as isize);
    }

    #[test]
    fn empty_and_unicode_substitutions_use_the_model_formatter() {
        let template = text::held_units(WonText::from("<< <s1>/<s2>").units());
        let arg = text::held_units(WonText::from("Ångström").units());
        for (input, expected) in [(arg, "< Ångström/"), (0, "< /")] {
            let value = text::format(template, input);
            assert_eq!(text::won_text(value), WonText::from(expected));
            text::release(value);
        }
        text::release(arg);
        text::release(template);
    }
}
