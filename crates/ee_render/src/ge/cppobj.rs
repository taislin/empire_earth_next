//! The C++ objects of the Graphics Engine's classes, read in place (R4.3, seventeenth part).
//!
//! Every class whose state is a Rust object (`GEModel`, `GEMaterial`, `GEFont`, `GETexture`, `GEBitmap`,
//! `GEFontBitmap`, `GEText`, `GEWindow`, the primitives) keeps one member, that object. The reference-counted ones
//! derive from `UReferenceCounter`: a vtable pointer, the count, then the object; the others are the object alone.
//! A Rust object handed a C++ pointer of one of them reads its Rust object here instead of asking its host, and
//! the hosts lose the operations that only crossed back into Rust. The C++ asserts the layouts
//! (GEBitmap.cpp, "the layouts Rust reads in place").
//!
//! The `UString`s and `UWideString`s the objects own are handles (the accessors return references to them): each is
//! its Rust-owned record's pointer, so the reads, assignments, comparisons and sizes are `ee_ustring`'s own
//! functions, called here.
//!
//! No reference made here is held across a call into C++.

use std::ffi::{c_char, c_void};

use ee_base::ustring::{EeUString, EeUWideString};

/// A `UReferenceCounter`-derived C++ object whose only member is its Rust object.
#[repr(C)]
pub struct CppCounted {
    /// The class's kind (`UReferenceCounter::mKind`, ee_base util refcount.rs).
    pub kind: usize,
    /// `mReferenceCount`.
    pub count: u32,
    /// The Rust object (`mRust`).
    pub rust: *mut c_void,
}

/// A C++ `GESurface`: the reference-counted object over its Rust surface (`mDX7`; dx7 surfobj.rs), then its logical
/// members (`mLogicalShift`, `mLogicalWidth`, `mLogicalHeight`). The C++ asserts the layout (DX7Rasterizer.cpp).
#[repr(C)]
pub struct CppSurface {
    pub counted: CppCounted,
    pub logical_shift: u32,
    pub logical_width: u32,
    pub logical_height: u32,
}

/// `GESurface::GetWidth()` (`height` false) / `GetHeight()`: its logical size (`ee_dx7sf_logical_size`'s, over the
/// logical members).
///
/// # Safety
/// `cpp` is a live `GESurface` over a Rust surface.
pub unsafe fn surface_logical_size(cpp: usize, height: bool) -> u32 {
    let s = &*(cpp as *const CppSurface);
    let set = if height { s.logical_height } else { s.logical_width };
    (&*s.counted.rust.cast::<crate::dx7::surfobj::EeDx7Surface>()).logical_size(set, s.logical_shift, height)
}

/// The Rust object of a reference-counted C++ object (`GEModel*`, `GEMaterial*`, `GEFont*`, `GETexture*`,
/// `GEBitmap*`, `GEFontBitmap*`); NULL for NULL.
///
/// # Safety
/// `cpp` is NULL or a live object of one of those classes.
pub unsafe fn counted<T>(cpp: usize) -> *mut T {
    if cpp == 0 {
        return std::ptr::null_mut();
    }
    (*(cpp as *const CppCounted)).rust.cast::<T>()
}

/// `obj->Reference()` of a reference-counted C++ object (`mReferenceCount++`, the header's inline member).
///
/// # Safety
/// `cpp` is a live reference-counted object.
pub unsafe fn reference(cpp: usize) {
    let count = &mut (*(cpp as *mut CppCounted)).count;
    *count = count.wrapping_add(1);
}

/// `obj->UReferenceCounter::Dereference()`: the last reference deletes the object by its kind.
///
/// # Safety
/// `cpp` is a live reference-counted object the caller holds a reference to.
pub unsafe fn release(cpp: usize) {
    ee_base::util::refcount::release(cpp as *mut c_void)
}

/// `obj->mReferenceCount`.
///
/// # Safety
/// `cpp` is a live reference-counted object.
pub unsafe fn reference_count(cpp: usize) -> u32 {
    (*(cpp as *const CppCounted)).count
}

/// The Rust object of a C++ object that is its Rust object alone (`GEText*`, `GEWindow*`, a primitive).
///
/// # Safety
/// `cpp` is NULL or a live object of one of those classes.
pub unsafe fn plain<T>(cpp: usize) -> *mut T {
    if cpp == 0 {
        return std::ptr::null_mut();
    }
    *(cpp as *const *mut T)
}

/// A C++ `GEScreen`: its texture manager, its rasterizer index and its Rust screen (`mDX7`; dx7 scrobj.rs). The C++
/// asserts the layout (DX7Rasterizer.cpp).
#[repr(C)]
pub struct CppScreen {
    pub texture_manager: *mut c_void,
    pub rasterizer_index: u32,
    pub dx7: *mut c_void,
}

/// A C++ `GEVertexArray` (or `GEPolygonArray`; no vtable since LLE/UI round 13, include/lle/GEVertexArray.h asserts
/// the layout): the GPU's vertices (indices), its Rust array (`vertarr.rs`).
#[repr(C)]
pub struct CppArray {
    pub data: *mut c_void,
    pub rust: *mut c_void,
}

/// A `GEVertexArray*`'s vertices (`GetVertices()`).
///
/// # Safety
/// `array` is a live vertex array.
pub unsafe fn vertices(array: usize) -> *mut c_void {
    (*(array as *const CppArray)).data
}

/// A `GEPolygonArray*`'s indices (`GetIndices()`).
///
/// # Safety
/// `array` is a live polygon array.
pub unsafe fn indices(array: usize) -> *const u16 {
    (*(array as *const CppArray)).data.cast::<u16>()
}

/// A `GEVertexArray*`'s `GetType()` (of its Rust array).
///
/// # Safety
/// `array` is a live vertex array over a Rust array.
pub unsafe fn vertex_type(array: usize) -> u32 {
    crate::ge::vertarr::ee_ge_va_type(
        &*(*(array as *const CppArray)).rust.cast::<crate::ge::vertarr::EeGeVertexArray>(),
    )
}

/// A C++ `UString`: its Rust-owned record's pointer (ee_base ustring handle.rs).
pub type CppUString = ee_base::ustring::EeUStringObj;

/// A C++ `UWideString`: its Rust-owned record's pointer (ee_base ustring handle.rs).
pub type CppUWideString = ee_base::ustring::EeUWideStringObj;

/// `sizeof(UString)` (an element of a `new UString[n]` array).
pub const USTRING_SIZE: usize = std::mem::size_of::<CppUString>();

/// The record of a C++ `UString`.
///
/// # Safety
/// `s` is a live `UString`.
pub unsafe fn ustr<'a>(s: usize) -> &'a mut EeUString {
    &mut *(*(s as *mut CppUString)).rec
}

/// The record of a C++ `UWideString`.
///
/// # Safety
/// `s` is a live `UWideString`.
pub unsafe fn wstr<'a>(s: usize) -> &'a mut EeUWideString {
    &mut *(*(s as *mut CppUWideString)).rec
}

/// `*target = *source` (`UString::operator=`).
///
/// # Safety
/// Both are live `UString`s.
pub unsafe fn str_assign(target: usize, source: usize) {
    ee_base::ustring::ee_ustring_assign(ustr(target), ustr(source))
}

/// `*target = UString(bytes)` (the bytes hold no NUL): a temporary string of the bytes assigned, then freed, as
/// the C++ statement did (the target's capacity follows `operator=`'s rule).
///
/// # Safety
/// `target` is a live `UString`.
pub unsafe fn str_set_bytes(target: usize, bytes: &[u8]) {
    ustr(target).assign_bytes(bytes);
}

/// `(const char*)*s`.
///
/// # Safety
/// `s` is a live `UString`.
pub unsafe fn str_text(s: usize) -> *const c_char {
    ustr(s).string
}

/// `s->GetLength()`.
///
/// # Safety
/// `s` is a live `UString`.
pub unsafe fn str_length(s: usize) -> u32 {
    ustr(s).length
}

/// `s->SizeOf()`.
///
/// # Safety
/// `s` is a live `UString`.
pub unsafe fn str_size_of(s: usize) -> u32 {
    ustr(s).size_of_record()
}

/// `*a == *b` (`UString::operator==`: `strcmp` of the texts is 0).
///
/// # Safety
/// Both are live `UString`s.
pub unsafe fn str_equal(a: usize, b: usize) -> bool {
    ustr(a).as_bytes() == ustr(b).as_bytes()
}

/// `&array[i]` of a `new UString[n]` array.
pub fn str_at(array: usize, i: usize) -> usize {
    array + i * USTRING_SIZE
}

/// `*target = *source` (`UWideString::operator=`).
///
/// # Safety
/// Both are live `UWideString`s.
pub unsafe fn wstr_assign(target: usize, source: usize) {
    if target != source {
        wstr(target).assign_from(wstr(source));
    }
}

/// `(const char*)*s` of a `UWideString`.
///
/// # Safety
/// `s` is a live `UWideString`.
pub unsafe fn wstr_text(s: usize) -> *const c_char {
    wstr(s).string
}

/// `s->GetLength()` of a `UWideString` (characters).
///
/// # Safety
/// `s` is a live `UWideString`.
pub unsafe fn wstr_length(s: usize) -> u32 {
    wstr(s).length
}

/// `s->GetTCHARLength()` of a `UWideString` (bytes).
///
/// # Safety
/// `s` is a live `UWideString`.
pub unsafe fn wstr_bytes(s: usize) -> u32 {
    wstr(s).byte_length
}

/// The strings the Graphics Engine's objects own, made and freed here (were the C++ hosts' `new UString`,
/// `new UString(copy)`, `new UWideString(characters)`, `new UString[n]` and their deletes: the Graphics Engine's
/// object and model hosts, LLE/UI round 5 fork D). A string is a handle in a Rust allocation (the C++ class's
/// layout, a record pointer), so the C++ reads and writes it in place as before; only these functions free it.
pub mod owned {
    use super::*;
    use ee_base::ustring::ee_ustring_new_copy;

    /// `new UString`.
    pub fn str_new() -> usize {
        Box::into_raw(Box::new(CppUString::new())) as usize
    }

    /// `new UString(*source)`.
    ///
    /// # Safety
    /// `source` is a live `UString`.
    pub unsafe fn str_new_copy(source: usize) -> usize {
        let rec = ee_ustring_new_copy(ustr(source));
        Box::into_raw(Box::new(CppUString { rec })) as usize
    }

    /// `delete s` of a string from [`str_new`] or [`str_new_copy`] (NULL: nothing).
    ///
    /// # Safety
    /// `s` is NULL or from those makers, not used again.
    pub unsafe fn str_delete(s: usize) {
        if s == 0 {
            return;
        }
        let mut b = Box::from_raw(s as *mut CppUString);
        b.free();
    }

    /// `new UWideString` (the default capacity).
    pub fn wstr_new_default() -> usize {
        Box::into_raw(Box::new(CppUWideString::new())) as usize
    }

    /// `new UWideString(text)`.
    ///
    /// # Safety
    /// `text` is a C string.
    pub unsafe fn wstr_new_text(text: *const std::ffi::c_char) -> usize {
        let bytes = std::ffi::CStr::from_ptr(text).to_bytes();
        Box::into_raw(Box::new(CppUWideString::from_bytes(bytes))) as usize
    }

    /// `new UWideString(characters)`.
    pub fn wstr_new(characters: u32) -> usize {
        Box::into_raw(Box::new(CppUWideString {
            rec: Box::into_raw(Box::new(EeUWideString::with_characters(characters))),
        })) as usize
    }

    /// `delete s` of a string from [`wstr_new`] or [`wstr_new_default`] (NULL: nothing).
    ///
    /// # Safety
    /// `s` is NULL or from those makers, not used again.
    pub unsafe fn wstr_delete(s: usize) {
        if s == 0 {
            return;
        }
        let mut b = Box::from_raw(s as *mut CppUWideString);
        b.free();
    }

    /// `new UString[n]`: `n` default strings in one allocation, after a word holding `n` (the C++ array cookie's
    /// part; `new UString[0]` is a distinct address too).
    pub fn str_array_new(n: usize) -> usize {
        let mut v: Vec<usize> = Vec::with_capacity(n + 1);
        v.push(n);
        for _ in 0..n {
            v.push(CppUString::new().rec as usize);
        }
        let p = Box::into_raw(v.into_boxed_slice()).cast::<usize>();
        // SAFETY: the strings follow the count
        unsafe { p.add(1) as usize }
    }

    /// `delete[] p` of an array from [`str_array_new`] (NULL: nothing).
    ///
    /// # Safety
    /// `p` is NULL or from [`str_array_new`], not used again.
    pub unsafe fn str_array_delete(p: usize) {
        if p == 0 {
            return;
        }
        let base = (p as *mut usize).sub(1);
        let n = *base;
        let b = Box::from_raw(std::ptr::slice_from_raw_parts_mut(base, n + 1));
        // the strings destroyed last to first, as `delete[]`
        for &rec in b[1..].iter().rev() {
            let mut s = CppUString { rec: rec as *mut EeUString };
            s.free();
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_owned_strings_are_handles() {
            unsafe {
                let s = str_new();
                assert!(!str_text(s).is_null());
                let c = str_new_copy(s);
                str_delete(s);
                str_delete(c);
                str_delete(0);
                let w = wstr_new(0x100);
                assert_eq!(wstr_length(w), 0);
                wstr_delete(w);
                let w = wstr_new_default();
                assert_eq!(wstr_bytes(w), 0);
                wstr_delete(w);
                let a = str_array_new(3);
                assert_eq!(ustr(str_at(a, 2)).length, 0);
                str_array_delete(a);
                let e = str_array_new(0);
                assert_ne!(e, 0);
                str_array_delete(e);
            }
        }
    }
}

/// The `GEBitmap`s and `GEText`s, made and freed only here (LLE/UI round 13: the C++ classes have no constructor or
/// destructor). A bitmap is a [`CppCounted`] of kind `GeBitmap` over its Rust bitmap (its last `Dereference` frees it
/// through [`bitmap_free`], registered with the kind); a text is its Rust text's pointer in a box. The owner the
/// game's hosts are handed is unused by them, so it is the C++ object.
pub mod made {
    use super::*;
    use crate::ge::bmpobj::EeGeBitmap;
    use crate::ge::game_hosts::{ee_ge_game_bmp_new, ee_ge_game_text_new};
    use crate::ge::smallobj::{ee_ge_text_destroy, EeGeText};
    use ee_base::util::refcount::{ee_ref_kind, EeRefKind};

    /// The kind's deletion: the Rust bitmap destroyed (its vertex array, its textures released), the box freed.
    unsafe extern "C" fn bitmap_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppCounted>());
        crate::ge::bmpobj::EeGeBitmap::destroy(b.rust.cast::<EeGeBitmap>());
    }

    /// `new GEBitmap`: white, unscaled, one texture slot per screen, one reference.
    pub fn ee_ge_bitmap_make() -> *mut c_void {
        // SAFETY: the deletion frees exactly what this makes
        let kind = unsafe { ee_ref_kind(EeRefKind::GeBitmap, bitmap_free) };
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        // SAFETY: the box is live until its last reference
        unsafe { (*b).rust = ee_ge_game_bmp_new(b.cast()).cast() };
        b.cast()
    }

    /// `new GEText(font)`.
    ///
    /// # Safety
    /// `font` is NULL or a live `GEFont`.
    pub unsafe fn ee_ge_text_make(font: *mut c_void) -> *mut c_void {
        let b = Box::into_raw(Box::new(core::ptr::null_mut::<EeGeText>()));
        *b = ee_ge_game_text_new(b.cast(), font);
        b.cast()
    }

    /// `delete text` (NULL: nothing).
    ///
    /// # Safety
    /// `text` is NULL or from [`ee_ge_text_make`], not used again.
    pub unsafe fn ee_ge_text_free(text: *mut c_void) {
        if text.is_null() {
            return;
        }
        ee_ge_text_destroy(*Box::from_raw(text.cast::<*mut EeGeText>()))
    }

    // ---- Rust-allocated GE shells (Batch B: moved out of User Interface.cpp's C++ hosts) ----

    /// `new GEVertexArray(kind, count)` (`NULL` if `kind > 1`).
    pub fn vertex_array_make(kind: u32, count: u32) -> *mut c_void {
        if kind > 1 {
            return core::ptr::null_mut();
        }
        let rust = crate::geval::vertarr::ee_ge_va_new(kind, count);
        // SAFETY: fresh vertex array
        let data = crate::geval::vertarr::ee_ge_va_vertices(unsafe { &mut *rust });
        Box::into_raw(Box::new(CppArray { data, rust: rust.cast() })).cast()
    }

    /// `delete (GEVertexArray*)p`.
    ///
    /// # Safety
    /// `p` is NULL or from [`vertex_array_make`], not used again.
    pub unsafe fn vertex_array_free(p: *mut c_void) {
        if p.is_null() {
            return;
        }
        let b = Box::from_raw(p.cast::<CppArray>());
        crate::geval::vertarr::ee_ge_va_destroy(b.rust.cast());
    }

    /// `new GEPolygonArray(count)`.
    pub fn polygon_array_make(count: u32) -> *mut c_void {
        let rust = crate::geval::vertarr::ee_ge_pa_new(count);
        // SAFETY: fresh polygon array
        let data = crate::geval::vertarr::ee_ge_pa_indices(unsafe { &mut *rust });
        Box::into_raw(Box::new(CppArray { data: data.cast(), rust: rust.cast() })).cast()
    }

    /// `delete (GEPolygonArray*)p`.
    ///
    /// # Safety
    /// `p` is NULL or from [`polygon_array_make`], not used again.
    pub unsafe fn polygon_array_free(p: *mut c_void) {
        if p.is_null() {
            return;
        }
        let b = Box::from_raw(p.cast::<CppArray>());
        crate::geval::vertarr::ee_ge_pa_destroy(b.rust.cast());
    }

    unsafe extern "C" fn font_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppCounted>());
        crate::ge::smallobj::ee_ge_font_destroy(b.rust.cast());
    }

    /// `new GEFont(name, size, style, quality)`.
    ///
    /// # Safety
    /// `name` is a live `const UString*`.
    pub unsafe fn font_make(name: *const c_void, size: u32, style: u32, quality: u32) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeFontRust, font_free);
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        (*b).rust = crate::ge::game_hosts::ee_ge_game_font_new(b.cast(), name, size, style, quality).cast();
        b.cast()
    }

    unsafe extern "C" fn font_bitmap_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppCounted>());
        crate::ge::fbobj::ee_ge_fb_destroy(b.rust.cast());
    }

    unsafe fn noop_fb_host(_: *mut c_void, _: crate::ge::fbobj::EeGeFbOp, _: *mut c_void, _: isize, _: isize) -> isize {
        0
    }

    /// `new GEFontBitmap(rasterizer, font, screen)`.
    ///
    /// # Safety
    /// `rasterizer` and `font` are live C++ objects.
    pub unsafe fn font_bitmap_make(rasterizer: *mut c_void, font: *mut c_void, screen: u32) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeFontBitmapRust, font_bitmap_free);
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        (*b).rust = crate::ge::fbobj::ee_ge_fb_new(noop_fb_host, b.cast(), rasterizer, font, screen).cast();
        b.cast()
    }

    unsafe extern "C" fn material_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppCounted>());
        crate::ge::smallobj::ee_ge_mat_destroy(b.rust.cast());
    }

    /// `new GEMaterial(screens, lods)`.
    pub fn material_make(screens: u32, lods: u32) -> *mut c_void {
        // SAFETY: the deletion frees what this makes; live box
        unsafe {
            let kind = ee_ref_kind(EeRefKind::GeMaterialRust, material_free);
            let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
            (*b).rust = crate::ge::game_hosts::ee_ge_game_mat_new(b.cast(), screens, lods).cast();
            b.cast()
        }
    }

    unsafe extern "C" fn model_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppCounted>());
        crate::ge::modobj::EeGeModel::destroy(b.rust.cast());
    }

    unsafe fn noop_mod_host(
        _: *mut c_void,
        _: crate::ge::modobj::EeGeModOp,
        _: *mut c_void,
        _: isize,
        _: isize,
        _: isize,
    ) -> isize {
        0
    }

    /// `new GEModel(manager)`.
    ///
    /// # Safety
    /// `manager` is a live `GEModelManager*`.
    pub unsafe fn model_make_empty(manager: *mut c_void) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeModelRust, model_free);
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        (*b).rust = crate::ge::modobj::ee_ge_mod_new(noop_mod_host, b.cast(), manager).cast();
        b.cast()
    }

    /// `new GEModel(args, name, manager)`.
    ///
    /// # Safety
    /// `counts` has 6 elements, `name` is a live `const UString*`, `manager` a live `GEModelManager*`.
    pub unsafe fn model_make_counts(
        counts: *const u32,
        name: *const c_void,
        flags: u32,
        manager: *mut c_void,
    ) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeModelRust, model_free);
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        (*b).rust =
            crate::ge::modobj::ee_ge_mod_new_with_counts(noop_mod_host, b.cast(), counts, name, flags, manager).cast();
        b.cast()
    }

    unsafe extern "C" fn texture_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppCounted>());
        crate::ge::texobj_tex::EeGeTexture::destroy(b.rust.cast());
    }

    unsafe fn noop_tex_host(
        _: *mut c_void,
        _: crate::ge::texobj_tex::EeGeTexOp,
        _: *mut c_void,
        _: isize,
        _: isize,
        _: isize,
    ) -> isize {
        0
    }

    /// `new GETexture(manager)`.
    ///
    /// # Safety
    /// `manager` is a live `GETextureManager*`.
    pub unsafe fn texture_make(manager: *mut c_void) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeTextureRust, texture_free);
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        (*b).rust = crate::ge::texobj_tex::ee_ge_tex_new(noop_tex_host, b.cast(), manager).cast();
        b.cast()
    }

    /// `new GETexture(surface, manager)`.
    ///
    /// # Safety
    /// `surface` and `manager` are live C++ objects.
    pub unsafe fn texture_make_on_surface(surface: *mut c_void, manager: *mut c_void) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeTextureRust, texture_free);
        let b = Box::into_raw(Box::new(CppCounted { kind, count: 1, rust: core::ptr::null_mut() }));
        (*b).rust = crate::ge::texobj_tex::ee_ge_tex_new_on_surface(noop_tex_host, b.cast(), manager, surface).cast();
        b.cast()
    }

    #[cfg(not(test))]
    unsafe extern "C" fn surface_free(object: *mut c_void) {
        let b = Box::from_raw(object.cast::<CppSurface>());
        crate::dx7::surfobj::ee_dx7sf_destroy(b.counted.rust.cast());
    }

    /// `new GESurface(gx_surface, desc, parent)`.
    ///
    /// # Safety
    /// `gx_surface`, `desc`, and `parent` are live.
    #[cfg(not(test))]
    pub unsafe fn surface_make(
        host: crate::dx7::surfobj::EeDx7ObjHostFn,
        gx_surface: *mut c_void,
        desc: *const crate::dx7::api::SurfaceDescription,
        parent: *mut c_void,
    ) -> *mut c_void {
        let kind = ee_ref_kind(EeRefKind::GeSurfaceRust, surface_free);
        let b = Box::into_raw(Box::new(CppSurface {
            counted: CppCounted { kind, count: 1, rust: core::ptr::null_mut() },
            logical_shift: 0,
            logical_width: 0,
            logical_height: 0,
        }));
        (*b).counted.rust = crate::dx7::surfobj::ee_dx7sf_new(host, b.cast(), gx_surface, desc, parent).cast();
        b.cast()
    }

    /// `new GEScreen(NULL, dd, UString(name), attached, shares_primary)`.
    ///
    /// # Safety
    /// `dd` is a live `GXDirectDraw*`, `name` a C string.
    #[cfg(not(test))]
    pub unsafe fn screen_make(
        host: crate::dx7::surfobj::EeDx7ObjHostFn,
        dd: *mut c_void,
        name: *const c_char,
        attached: bool,
        shares_primary: bool,
    ) -> *mut c_void {
        let s = Box::into_raw(Box::new(CppScreen {
            texture_manager: core::ptr::null_mut(),
            rasterizer_index: 0,
            dx7: core::ptr::null_mut(),
        }));
        let mut u = CppUString::from_bytes(std::ffi::CStr::from_ptr(name).to_bytes());
        let dx7 = crate::dx7::scrobj::ee_dx7sc_new(
            host,
            s.cast(),
            core::ptr::null_mut(),
            dd,
            std::ptr::from_ref(&u).cast(),
            attached,
            shares_primary,
        );
        (*s).dx7 = dx7.cast();
        crate::dx7::scrobj::ee_dx7sc_start(dx7);
        u.free();
        s.cast()
    }

    /// `delete (GEScreen*)p`.
    ///
    /// # Safety
    /// `p` is NULL or from [`screen_make`], not used again.
    #[cfg(not(test))]
    pub unsafe fn screen_free(p: *mut c_void) {
        if p.is_null() {
            return;
        }
        let b = Box::from_raw(p.cast::<CppScreen>());
        crate::dx7::scrobj::ee_dx7sc_destroy(b.dx7.cast());
    }
}

/// A C++-layout `UString` made and freed by Rust (the unit tests' hosts).
#[cfg(test)]
pub mod testing {
    use super::*;

    /// `new UString` as the tests' hosts make it.
    pub fn new_ustring(text: &str) -> usize {
        Box::into_raw(Box::new(CppUString::from_str_bytes(text))) as usize
    }

    /// `new UString` (the default capacity), as the tests' hosts make it.
    pub fn new_ustring_default() -> usize {
        Box::into_raw(Box::new(CppUString::new())) as usize
    }

    /// `delete` of a string from [`new_ustring`] or [`new_ustring_default`].
    ///
    /// # Safety
    /// `s` is from [`new_ustring`] and not used again.
    pub unsafe fn delete_ustring(s: usize) {
        let mut b = Box::from_raw(s as *mut CppUString);
        b.free();
    }

    /// `new UString[n]` (empty strings), as one allocation of `n` C++-layout strings.
    pub fn new_ustring_array(n: usize) -> usize {
        // one string at least: a `new UString[0]` is a distinct address too
        let mut v: Vec<CppUString> = Vec::with_capacity(n.max(1));
        for _ in 0..n.max(1) {
            v.push(CppUString::new());
        }
        let b = v.into_boxed_slice();
        let len = b.len();
        let p = Box::into_raw(b).cast::<CppUString>() as usize;
        ARRAYS.with(|a| a.borrow_mut().push((p, len)));
        p
    }

    /// `delete[]` of an array from [`new_ustring_array`].
    ///
    /// # Safety
    /// `p` is from [`new_ustring_array`] and not used again.
    pub unsafe fn delete_ustring_array(p: usize) {
        let len = ARRAYS.with(|a| {
            let mut a = a.borrow_mut();
            let at = a.iter().position(|e| e.0 == p).expect("a string array of new_ustring_array");
            a.remove(at).1
        });
        let mut b = Box::from_raw(std::ptr::slice_from_raw_parts_mut(p as *mut CppUString, len));
        for s in b.iter_mut() {
            s.free();
        }
    }

    /// The text of a C++-layout string.
    ///
    /// # Safety
    /// `s` is a live string.
    pub unsafe fn text(s: usize) -> String {
        String::from_utf8_lossy(ustr(s).text_bytes()).into_owned()
    }

    /// `new UWideString(capacity)` as the tests' hosts make it.
    pub fn new_uwstring(characters: u32) -> usize {
        Box::into_raw(Box::new(CppUWideString {
            rec: Box::into_raw(Box::new(EeUWideString::with_characters(characters))),
        })) as usize
    }

    /// A `UWideString` holding `text`.
    pub fn new_uwstring_text(text: &str) -> usize {
        let mut rec = EeUWideString::with_characters(0x100);
        rec.assign_str(text);
        Box::into_raw(Box::new(CppUWideString { rec: Box::into_raw(Box::new(rec)) })) as usize
    }

    /// `delete` of a string from [`new_uwstring`].
    ///
    /// # Safety
    /// `s` is from [`new_uwstring`] and not used again.
    pub unsafe fn delete_uwstring(s: usize) {
        let mut b = Box::from_raw(s as *mut CppUWideString);
        b.free();
    }

    /// The text of a C++-layout wide string.
    ///
    /// # Safety
    /// `s` is a live string.
    pub unsafe fn wtext(s: usize) -> String {
        wstr(s).as_str_lossy().into_owned()
    }

    thread_local! {
        static ARRAYS: std::cell::RefCell<Vec<(usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// A C++-layout reference-counted object around a Rust object (count 1).
    pub fn new_counted(rust: *mut c_void) -> usize {
        Box::into_raw(Box::new(CppCounted { kind: 0, count: 1, rust })) as usize
    }

    /// Frees an object from [`new_counted`] (not its Rust object).
    ///
    /// # Safety
    /// `cpp` is from [`new_counted`] and not used again.
    pub unsafe fn delete_counted(cpp: usize) {
        drop(Box::from_raw(cpp as *mut CppCounted));
    }

    /// A C++-layout plain object (its Rust object alone).
    pub fn new_plain(rust: *mut c_void) -> usize {
        Box::into_raw(Box::new(rust)) as usize
    }

    /// Frees an object from [`new_plain`].
    ///
    /// # Safety
    /// `cpp` is from [`new_plain`] and not used again.
    pub unsafe fn delete_plain(cpp: usize) {
        drop(Box::from_raw(cpp as *mut *mut c_void));
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn strings_read_and_write_in_place() {
        let a = new_ustring("alpha");
        let b = new_ustring("beta");
        unsafe {
            assert_eq!(str_length(a), 5);
            assert!(!str_equal(a, b));
            str_assign(a, b);
            assert!(str_equal(a, b));
            assert_eq!(text(a), "beta");
            str_set_bytes(a, b"gamma ray");
            assert_eq!(text(a), "gamma ray");
            assert_eq!(str_length(a), 9);
            assert_eq!(*str_text(a) as u8, b'g');
            assert_eq!(str_size_of(a), ustr(a).size_of_record());
            delete_ustring(a);
            delete_ustring(b);
        }
        let arr = new_ustring_array(3);
        unsafe {
            let s = new_ustring("x");
            str_assign(str_at(arr, 2), s);
            assert_eq!(text(str_at(arr, 2)), "x");
            assert_eq!(text(str_at(arr, 1)), "");
            delete_ustring(s);
            delete_ustring_array(arr);
        }
        let w = new_uwstring_text("h\u{e9}llo");
        let v = new_uwstring(16);
        unsafe {
            assert_eq!(wstr_length(w), 5);
            assert_eq!(wstr_bytes(w), 6);
            wstr_assign(v, w);
            assert_eq!(wtext(v), "h\u{e9}llo");
            assert_eq!(*wstr_text(v) as u8, b'h');
            delete_uwstring(w);
            delete_uwstring(v);
        }
    }

    #[test]
    fn counted_objects_hold_their_rust_object_after_the_count() {
        let mut target = 7u32;
        let cpp = new_counted(std::ptr::from_mut(&mut target).cast());
        unsafe {
            assert_eq!(*counted::<u32>(cpp), 7);
            assert_eq!(reference_count(cpp), 1);
            reference(cpp);
            assert_eq!(reference_count(cpp), 2);
            assert!(counted::<u32>(0).is_null());
            delete_counted(cpp);
        }
        let p = new_plain(std::ptr::from_mut(&mut target).cast());
        unsafe {
            assert_eq!(*plain::<u32>(p), 7);
            assert!(plain::<u32>(0).is_null());
            delete_plain(p);
        }
        assert_eq!(std::mem::size_of::<CppCounted>(), 3 * std::mem::size_of::<usize>());
    }
}
