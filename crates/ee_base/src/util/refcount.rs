//! `UReferenceCounter`'s kinds and its last `Dereference` (LLE/UI round 12; `include/lle/UReferenceCounter.h`). The
//! original's base had a vtable whose one slot was the virtual destructor; the port's base keeps that word for the
//! object's kind ([`EeRefKind`]) and deletes an object whose last reference goes by a match on it: each kind's
//! deletion is the C++ `delete` of its class, registered by the class's constructors (`URefKind<T>`), as the network
//! messages' deletions are (ee_game lle nemsg.rs). The layout is unchanged: the kind at 0, the count after it.

#![deny(unsafe_op_in_unsafe_fn)]

use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering};

/// The classes counted by `UReferenceCounter` (the word at offset 0).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeRefKind {
    /// `GETexture`
    GeTexture = 1,
    /// `GESurface`
    GeSurface,
    /// `GEMaterial`
    GeMaterial,
    /// `GEModel`
    GeModel,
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
    /// `EEAction` with no members of its own (the lobby's call, the sim editor's step)
    Action,
    /// `EEARust` (every game and editor action)
    ActionRust,
    /// `EEUnitClass`
    UnitClass,
    /// `EEGraphicEffect`
    GraphicEffect,
    /// `EEMusicObject`
    MusicObject,
    /// `FSPath` made in Rust (ee_base fs path_obj.rs `path_object_new`; LLE/UI round 13)
    FsPathRust,
    /// `UIEvent` made in Rust (ee_ui eventobj.rs `event_new`)
    UiEventRust,
    /// `GEFont` made in Rust (ee_render cppobj.rs `ee_ge_font_make`)
    GeFontRust,
    /// `GEFontBitmap` made in Rust (ee_render cppobj.rs `ee_ge_font_bitmap_make`)
    GeFontBitmapRust,
    /// `GEMaterial` made in Rust (ee_render cppobj.rs `ee_ge_material_make`)
    GeMaterialRust,
    /// `GEModel` made in Rust (ee_render cppobj.rs `ee_ge_model_make_*`)
    GeModelRust,
    /// `GETexture` made in Rust (ee_render cppobj.rs `ee_ge_texture_make*`)
    GeTextureRust,
    /// `GESurface` made in Rust (ee_render cppobj.rs `ee_ge_surface_make`)
    GeSurfaceRust,
}

const KINDS: usize = EeRefKind::GeSurfaceRust as usize + 1;

/// The kinds' deletions (`delete static_cast<T*>(object)`), registered by their constructors.
static DELETES: [AtomicPtr<c_void>; KINDS] = [const { AtomicPtr::new(core::ptr::null_mut()) }; KINDS];
/// Rust-ABI deletions for Rust-owned refcounted kinds.
static RUST_DELETES: [AtomicPtr<c_void>; KINDS] = [const { AtomicPtr::new(core::ptr::null_mut()) }; KINDS];

/// `UReferenceCounter::mReferenceCount`'s offset, after the kind word.
const COUNT_AT: usize = core::mem::size_of::<usize>();

/// Deletion callback registered by each refcounted kind (C ABI for legacy callers).
pub type DeleteFn = unsafe extern "C" fn(object: *mut c_void);
/// Rust-ABI deletion callback registered by Rust-owned refcounted kinds.
pub type RustDeleteFn = unsafe fn(object: *mut c_void);

/// Registers `delete_fn` as the deletion of `kind`'s objects and answers the kind word (`URefKind<T>`, every
/// constructor of a counted class).
///
/// # Safety
/// `delete_fn` deletes an object of `kind`'s class.
pub unsafe fn ee_ref_kind(kind: EeRefKind, delete_fn: DeleteFn) -> usize {
    DELETES[kind as usize].store(delete_fn as *mut c_void, Ordering::Release);
    kind as usize
}

/// Registers a Rust-ABI `delete_fn` as the deletion of `kind`'s objects and answers the kind word.
///
/// # Safety
/// `delete_fn` deletes an object of `kind`'s class.
pub unsafe fn ee_ref_kind_rust(kind: EeRefKind, delete_fn: RustDeleteFn) -> usize {
    RUST_DELETES[kind as usize].store(delete_fn as *mut c_void, Ordering::Release);
    kind as usize
}

/// `Reference()`.
///
/// # Safety
/// `object` is a live counted object.
pub unsafe fn reference(object: *mut c_void) {
    // SAFETY: its count (the callers' contract)
    unsafe { *object.cast::<u8>().add(COUNT_AT).cast::<u32>() += 1 }
}

/// `Dereference()`: the last reference deletes the object by its kind.
///
/// # Safety
/// `object` is a live counted object the caller holds a reference to.
pub unsafe fn release(object: *mut c_void) {
    // SAFETY: its count and kind word at offset 0 (the callers' contract)
    unsafe {
        let count = &mut *object.cast::<u8>().add(COUNT_AT).cast::<u32>();
        *count -= 1;
        if *count == 0 {
            let kind = *object.cast::<usize>();
            let rust_del = RUST_DELETES.get(kind).map_or(core::ptr::null_mut(), |d| d.load(Ordering::Acquire));
            if !rust_del.is_null() {
                core::mem::transmute::<*mut c_void, RustDeleteFn>(rust_del)(object);
            } else {
                let delete_fn = DELETES.get(kind).map_or(core::ptr::null_mut(), |d| d.load(Ordering::Acquire));
                assert!(!delete_fn.is_null(), "UReferenceCounter: no deletion for kind {kind}");
                core::mem::transmute::<*mut c_void, DeleteFn>(delete_fn)(object);
            }
        }
    }
}
