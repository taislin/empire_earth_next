//! `UReferenceCounter`'s kinds and its last `Dereference` (LLE/UI round 12; `include/lle/UReferenceCounter.h`). The
//! original's base had a vtable whose one slot was the virtual destructor; the port's base keeps that word for the
//! object's kind ([`EeRefKind`]) and deletes an object whose last reference goes by a match on it: each kind's
//! deletion is the C++ `delete` of its class, registered by the class's constructors (`URefKind<T>`), as the network
//! messages' deletions are (ee_game lle nemsg.rs). The layout is unchanged: the kind at 0, the count after it.

use core::ffi::c_void;
use std::sync::OnceLock;

/// The classes counted by `UReferenceCounter` (the word at offset 0).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeRefKind {
    /// `GETexture`
    GeTexture = 1,
    /// `GESurface`
    GeSurface,
    /// `GEBitmap`
    GeBitmap,
    /// `GEFont`
    GeFont,
    /// `GEFontBitmap`
    GeFontBitmap,
    /// `FSPath`
    FsPath,
    /// `UIEvent`
    UiEvent,
    // 8 and 9 were the two action headers. Their queue now uses game-owned handles.
    /// `EEUnitClass`
    UnitClass = 10,
    /// `EEGraphicEffect`
    GraphicEffect,
    /// `EEMusicObject`
    MusicObject,
    /// `FSPath` made in Rust (ee_base fs path_obj.rs `path_object_new`; LLE/UI round 13)
    FsPathRust,
    /// Game event registered by `ee_game::screens::game_event`
    UiEventRust,
    /// `GEFont` made in Rust (ee_render cppobj.rs `ee_ge_font_make`)
    GeFontRust,
    /// Reserved for the retired GEFontBitmap wrapper.
    GeFontBitmapRust,
    /// `GETexture` made in Rust (ee_render cppobj.rs `ee_ge_texture_make*`)
    GeTextureRust,
    /// `GESurface` made in Rust (ee_render cppobj.rs `ee_ge_surface_make`)
    GeSurfaceRust,
}

const KINDS: usize = EeRefKind::GeSurfaceRust as usize + 1;

/// Constructors for a kind always register the same Rust destructor. Keep
/// its function type intact from registration through the last release.
pub type RustDeleteFn = unsafe fn(object: *mut c_void);
static DELETES: [OnceLock<RustDeleteFn>; KINDS] = [const { OnceLock::new() }; KINDS];

/// `UReferenceCounter::mReferenceCount` follows the kind word.
const COUNT_AT: usize = core::mem::size_of::<usize>();

/// Install the destructor once and return the object's kind word.
///
/// # Safety
/// Every constructor for this kind must supply a destructor valid for all
/// objects of the kind, including objects created by other threads.
pub unsafe fn ee_ref_kind_rust(kind: EeRefKind, delete_fn: RustDeleteFn) -> usize {
    DELETES[kind as usize].get_or_init(|| delete_fn);
    kind as usize
}

/// `Reference()`.
///
/// # Safety
/// `object` is a live counted object.
pub unsafe fn reference(object: *mut c_void) {
    *object.cast::<u8>().add(COUNT_AT).cast::<u32>() += 1;
}

/// `Dereference()`: the last reference deletes the object by its kind.
///
/// # Safety
/// `object` is a live counted object the caller holds a reference to.
pub unsafe fn release(object: *mut c_void) {
    let count = &mut *object.cast::<u8>().add(COUNT_AT).cast::<u32>();
    *count -= 1;
    if *count == 0 {
        let kind = *object.cast::<usize>();
        let delete = DELETES
            .get(kind)
            .and_then(OnceLock::get)
            .unwrap_or_else(|| panic!("UReferenceCounter: no deletion for kind {kind}"));
        delete(object);
    }
}

#[cfg(test)]
#[path = "refcount_tests.rs"]
mod tests;
