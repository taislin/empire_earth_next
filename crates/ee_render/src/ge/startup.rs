//! The Graphics Engine's start-up (Graphics Engine.cpp's `GEInitialize` and `GEShutdown`): the shutdown hook, the
//! built-in fonts, and the T&L rasterizer added when it activates and finds a screen (the original's `PIMIsValid`:
//! activate, count the screens, deactivate). The calls are Rust's (`direct`) but the rasterizer itself, a C++ static
//! (`direct`, lle/GERasterizer.h).

use std::ffi::c_void;

use crate::ge::rastobj::ee_ge_rast_list;

ee_base::cpp_shims! {
    trait GeStartCpp;
    fn fonts_register_builtin() -> bool = direct::fonts_register_builtin;
    fn fonts_missing() = direct::fonts_missing;
    fn tnl_rasterizer() -> *mut c_void = direct::tnl_rasterizer;
    fn activate(rasterizer: *mut c_void) -> i32 = direct::activate;
    fn screen_count(rasterizer: *mut c_void) -> u32 = direct::screen_count;
    fn deactivate(rasterizer: *mut c_void) = direct::deactivate;
}

/// The start-up's calls Rust answers itself. A `GERasterizer` is its record (lle/GERasterizer.h): the Rust
/// rasterizer, then the DX7 one.
#[cfg(not(test))]
mod direct {
    use std::ffi::c_void;

    use crate::dx7::rastobj::{ee_dx7r_deactivate, EeDx7Rasterizer};
    use crate::ge::rastobj::{ee_ge_rast_get, EeGeRastVal, EeGeRasterizer};

    use ee_base::plat_ui::font::PlatFontRegisterBuiltIn;

    /// `GERasterizer`'s members (lle/GERasterizer.h, field for field).
    #[repr(C)]
    struct CppRasterizer {
        rust: *mut EeGeRasterizer,
        dx7: *mut EeDx7Rasterizer,
    }

    fn of(rasterizer: *mut c_void) -> &'static CppRasterizer {
        // SAFETY: the game's rasterizer, a C++ static
        unsafe { &*(rasterizer as *const CppRasterizer) }
    }

    pub fn fonts_register_builtin() -> bool {
        PlatFontRegisterBuiltIn() != 0
    }

    pub fn fonts_missing() {
        ee_base::error::verify(
            "Graphics Engine.cpp",
            0,
            "PlatFontRegisterBuiltIn() (the fonts built into the program: PlatFontData.c)",
        );
    }

    pub fn tnl_rasterizer() -> *mut c_void {
        static TNL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *TNL.get_or_init(|| {
            let mut name = ee_base::ustring::EeUStringObj::from_str_bytes("Direct3D Hardware TnL");
            let p = Box::into_raw(Box::new(CppRasterizer { rust: core::ptr::null_mut(), dx7: core::ptr::null_mut() }));
            // SAFETY: UString is one pointer to EeUString; ee_ge_game_rast_new copies the name via str_new_copy.
            unsafe {
                let rust = crate::ge::game_hosts::ee_ge_game_rast_new(p.cast(), core::ptr::from_ref(&name).cast());
                (*p).rust = rust;
                (*p).dx7 = crate::ge::game_hosts::ee_ge_game_dx7r_new(p.cast(), rust, true);
                name.free();
            }
            p as usize
        }) as *mut c_void
    }

    pub fn activate(rasterizer: *mut c_void) -> i32 {
        // SAFETY: the rasterizer's Rust object
        unsafe { crate::ge::rastobj::EeGeRasterizer::activate(of(rasterizer).rust) as i32 }
    }

    pub fn screen_count(rasterizer: *mut c_void) -> u32 {
        // SAFETY: as above
        unsafe { ee_ge_rast_get(of(rasterizer).rust, EeGeRastVal::ScreenCount) as u32 }
    }

    pub fn deactivate(rasterizer: *mut c_void) {
        // SAFETY: the rasterizer's DX7 object
        unsafe { ee_dx7r_deactivate(of(rasterizer).dx7) };
    }
}

/// The engine's own lists the start-up changes (Rust's: the shutdown list, the rasterizers).
pub trait GeStartLists {
    fn register_shutdown(&mut self, function: unsafe extern "C" fn(bool));
    /// `ee_ge_rast_list`: 0 clears, 1 adds.
    fn rasterizers(&mut self, op: u32, rasterizer: *mut c_void);
}

#[cfg(not(test))]
struct Lists;

#[cfg(not(test))]
impl GeStartLists for Lists {
    fn register_shutdown(&mut self, function: unsafe extern "C" fn(bool)) {
        ee_base::util::system::ee_util_register_shutdown(function);
    }
    fn rasterizers(&mut self, op: u32, rasterizer: *mut c_void) {
        ee_ge_rast_list(op, rasterizer, 0);
    }
}

/// `GEShutdown`: forgets the rasterizers.
unsafe extern "C" fn shutdown(_forced: bool) {
    ee_ge_rast_list(0, std::ptr::null_mut(), 0);
}

/// `GEInitialize`: always 0 (`kErrorOK`). A built-in font that does not register stops the game (ESVerify): its
/// fonts would fall back to another face, or with none have no platform font and a height of 0.
pub fn initialize<C: GeStartCpp, L: GeStartLists>(c: &mut C, lists: &mut L) -> i32 {
    lists.register_shutdown(shutdown);
    if !c.fonts_register_builtin() {
        c.fonts_missing();
    }
    lists.rasterizers(0, std::ptr::null_mut());
    let rasterizer = c.tnl_rasterizer();
    let valid = c.activate(rasterizer) == 0 && c.screen_count(rasterizer) > 0;
    c.deactivate(rasterizer);
    if valid {
        lists.rasterizers(1, rasterizer);
    }
    0
}

/// `GEInitialize(directory, instance)` (neither is read: the instance went to GEScreen::sInstance, which nothing read).
#[cfg(not(test))]
pub fn ee_ge_initialize(_instance: *mut c_void) -> i32 {
    initialize(&mut ee_base::shim::ShimFfi, &mut Lists)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    #[derive(Default)]
    struct FakeLists(Vec<String>);

    impl GeStartLists for FakeLists {
        fn register_shutdown(&mut self, _function: unsafe extern "C" fn(bool)) {
            self.0.push("shutdown".into());
        }
        fn rasterizers(&mut self, op: u32, rasterizer: *mut c_void) {
            self.0.push(format!("list({op}, {rasterizer:?})"));
        }
    }

    #[test]
    fn a_rasterizer_with_a_screen_is_added() {
        let mut c = ShimFake::default();
        c.answer("fonts_register_builtin", &[1]).answer("tnl_rasterizer", &[0x40]);
        c.answer("activate", &[0]).answer("screen_count", &[1]);
        let mut l = FakeLists::default();
        assert_eq!(initialize(&mut c, &mut l), 0);
        assert_eq!(
            c.calls(),
            "fonts_register_builtin()\ntnl_rasterizer()\nactivate(0x40)\nscreen_count(0x40)\n\
             deactivate(0x40)"
        );
        assert_eq!(l.0, ["shutdown", "list(0, 0x0)", "list(1, 0x40)"]);
    }

    #[test]
    fn a_failed_activation_counts_no_screens_and_adds_nothing() {
        let mut c = ShimFake::default();
        c.answer("fonts_register_builtin", &[0]).answer("tnl_rasterizer", &[0x40]).answer("activate", &[9]);
        let mut l = FakeLists::default();
        initialize(&mut c, &mut l);
        assert_eq!(
            c.calls(),
            "fonts_register_builtin()\nfonts_missing()\ntnl_rasterizer()\nactivate(0x40)\n\
             deactivate(0x40)"
        );
        assert_eq!(l.0, ["shutdown", "list(0, 0x0)"]);
        let mut c = ShimFake::default();
        c.answer("fonts_register_builtin", &[1]).answer("tnl_rasterizer", &[0x40]);
        c.answer("activate", &[0]).answer("screen_count", &[0]);
        let mut l = FakeLists::default();
        initialize(&mut c, &mut l);
        assert_eq!(l.0, ["shutdown", "list(0, 0x0)"]);
    }
}
