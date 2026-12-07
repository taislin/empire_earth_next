//! The one-statement C++ shims the toolkit's moved host cases call (UI lane round 10: "calling C++ from Rust is
//! fine"). Each shim is an `extern "C"` function of ONE statement in the toolkit's own C++ file (`ee_uicpp_*`, in
//! `src/Low-Level Engine/User Interface`): a call on a C++ object (a form's virtuals, a bitmap, a texture, the
//! rasterizer, the sound manager, the database files), no logic. The logic that called them is Rust's (the `lle_*`
//! modules), generic over [`Cpp`] so that its tests run on [`Fake`], which logs every call.
//!
//! The moved logic plugs into a host before the C++ one: the C++ class hands Rust the host `ee_ui_*_host` (a Rust
//! `extern "C"` function, absent from a test binary), which answers the moved ops and passes the others to the C++
//! host (`ee_uicpp_*_host`, one statement). The goldens build their objects over their own hosts, so they do not
//! see it.
//!
//! [`shims!`] makes, from one list, the trait, the FFI implementation ([`Ffi`], absent from a test binary) and the
//! fake (the same macro as ee_game's `screens/game_cpp.rs`). A shim's arguments are plain numbers, pointers
//! (`usize`), [`EeUiShimText`] (bytes handed in) and the out numbers (`EeUiShim*Out`).

// the logic is the game's hosts (absent from the crate's own tests)
#![cfg_attr(test, allow(dead_code))]

#[allow(unused_imports)]
use core::fmt;

use crate::obj::EeUiOp;

/// Bytes handed to a shim (valid for the call): `ee/EEScreensShims.h`'s `EeUiShimText`.
#[derive(Clone, Copy)]
pub struct EeUiShimText {
    pub ptr: *const u8,
    pub len: usize,
}

impl EeUiShimText {
    pub fn of(bytes: &[u8]) -> Self {
        EeUiShimText { ptr: bytes.as_ptr(), len: bytes.len() }
    }
}

impl fmt::Debug for EeUiShimText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // SAFETY: a text lives for the call it is handed to (`of`'s slice)
        let bytes = if self.len == 0 { &[][..] } else { unsafe { core::slice::from_raw_parts(self.ptr, self.len) } };
        write!(f, "{:?}", String::from_utf8_lossy(bytes))
    }
}

/// A record handed to a shim (valid for the call; the C++ reads it as its struct): the C++ side's `EeUiShimText`.
#[derive(Clone, Copy)]
pub struct EeUiShimBytes {
    pub ptr: *const u8,
    pub len: usize,
}

impl EeUiShimBytes {
    pub fn of(bytes: &[u8]) -> Self {
        EeUiShimBytes { ptr: bytes.as_ptr(), len: bytes.len() }
    }
}

impl fmt::Debug for EeUiShimBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bytes({})", self.len)
    }
}

/// A number a shim writes (an out argument of the call it makes: `unsigned long&`, `FSFileSpec*&`, `int32_t*`).
macro_rules! out_types {
    ($($(#[$m:meta])* $name:ident: $t:ty),*) => {$(
        $(#[$m])*
        #[repr(transparent)]
        #[derive(Clone, Copy)]
        pub struct $name(pub *mut $t);

        impl $name {
            #[allow(dead_code)]
            pub fn of(out: &mut $t) -> Self {
                $name(out)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("out")
            }
        }

        impl ShimArg for $name {
            #[cfg(test)]
            fn fake(self, name: &'static str, fake: &mut Fake) {
                let v = fake.outs.get_mut(name).and_then(|q| if q.is_empty() { None } else { Some(q.remove(0)) });
                // SAFETY: the out number of the call
                unsafe { *self.0 = v.unwrap_or(0) as $t };
            }
        }
    )*};
}
out_types!(
    /// An `unsigned long&`.
    EeUiShimULongOut: u32,
    /// A pointer out (`FSFileSpec*&`, as an address).
    EeUiShimPtrOut: usize,
    /// An `int32_t*`.
    EeUiShimI32Out: i32,
    /// A `long&`.
    EeUiShimLongOut: i32,
    /// A `float*` (the C++ writes as many floats as the call says: four texture coordinates are eight).
    EeUiShimF32Out: f32,
    /// A `uint8_t*` (a record the C++ reads into).
    EeUiShimU8Out: u8
);

/// A shim's argument type (only the fake asks it).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) trait ShimArg: Copy + fmt::Debug {
    /// The fake's part of the call (an out text gets the fake's next text for the shim).
    #[cfg(test)]
    fn fake(self, _name: &'static str, _fake: &mut Fake) {}
}

macro_rules! plain_args {
    ($($t:ty),*) => { $(impl ShimArg for $t {})* };
}
plain_args!(u8, u32, i32, u64, i64, usize, isize, f32, bool, EeUiShimText, EeUiShimBytes);

/// A shim's answer type (the fake's answers are i64s).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) trait ShimRet {
    fn from_fake(v: i64) -> Self;
}

macro_rules! rets {
    ($($t:ty),*) => { $(impl ShimRet for $t { fn from_fake(v: i64) -> Self { v as $t } })* };
}
rets!(u8, u32, i32, u64, i64, usize, isize, f32);

impl ShimRet for () {
    fn from_fake(_: i64) -> Self {}
}

impl ShimRet for bool {
    fn from_fake(v: i64) -> Self {
        v != 0
    }
}

/// The recording fake: every call logged as `name(args)`; answers and out numbers from per-shim queues (0 once a
/// queue is empty).
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Fake {
    pub log: Vec<String>,
    pub answers: std::collections::BTreeMap<&'static str, Vec<i64>>,
    pub outs: std::collections::BTreeMap<&'static str, Vec<i64>>,
}

#[cfg(test)]
impl Fake {
    /// The shim `name` answers `values`, one per call.
    pub fn answer(&mut self, name: &'static str, values: &[i64]) -> &mut Self {
        self.answers.entry(name).or_default().extend_from_slice(values);
        self
    }
    /// The shim `name`'s out number is `value` (one per call).
    pub fn out(&mut self, name: &'static str, value: i64) -> &mut Self {
        self.outs.entry(name).or_default().push(value);
        self
    }
    fn next(&mut self, name: &'static str) -> i64 {
        match self.answers.get_mut(name) {
            Some(q) if !q.is_empty() => q.remove(0),
            _ => 0,
        }
    }
    /// The log, each call on its own line.
    pub fn calls(&self) -> String {
        self.log.join("\n")
    }
}

/// One call of a host (`EeUiHostFn`'s arguments): `obj` the C++ object, `f` its float buffer (four floats, twelve
/// for a wide op).
pub struct HostArgs {
    pub obj: usize,
    pub op: EeUiOp,
    pub a: isize,
    pub b: isize,
    pub c: isize,
    pub d: isize,
    pub f: *mut f32,
}

impl HostArgs {
    /// A call over a local buffer (the tests').
    pub fn new(obj: usize, op: EeUiOp, abcd: [isize; 4], f: &mut [f32]) -> Self {
        HostArgs { obj, op, a: abcd[0], b: abcd[1], c: abcd[2], d: abcd[3], f: f.as_mut_ptr() }
    }
    /// `f[i]` (0 without a buffer).
    pub fn f(&self, i: usize) -> f32 {
        if self.f.is_null() {
            return 0.0;
        }
        // SAFETY: the host's buffer holds the floats its op reads
        unsafe { *self.f.add(i) }
    }
    /// `f[i] = v`.
    pub fn set_f(&self, i: usize, v: f32) {
        if !self.f.is_null() {
            // SAFETY: the host's buffer holds the floats its op writes
            unsafe { *self.f.add(i) = v }
        }
    }
    /// `f[i]`'s bits set to `bits` (a number answered in the float buffer).
    pub fn set_f_bits(&self, i: usize, bits: u32) {
        self.set_f(i, f32::from_bits(bits));
    }
    /// `a` as an address.
    pub fn pa(&self) -> usize {
        self.a as usize
    }
    /// `b` as an address.
    pub fn pb(&self) -> usize {
        self.b as usize
    }
    /// The four floats from `f[0]` (a rectangle: bottom, left, right, top).
    pub fn f4(&self) -> [f32; 4] {
        [self.f(0), self.f(1), self.f(2), self.f(3)]
    }
}

/// A host's call (`ee_ui_*_host`, declared for C++ by their modules' generated headers): the moved ops are `call`'s
/// (`fn(&mut impl Cpp, &HostArgs) -> Option<isize>`), the others the class's tables' (`lle_hosts.rs`: the C++ cases'
/// one-statement shims).
///
/// # Safety
/// The C++ class's host contract: `obj` its live object, `f` the live floats its op reads and writes.
#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn host(
    call: fn(&mut Ffi, &HostArgs) -> Option<isize>,
    tables: &[crate::lle_hosts::Table],
    obj: *mut core::ffi::c_void,
    op: EeUiOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    f: *mut f32,
) -> isize {
    let args = HostArgs { obj: obj as usize, op, a, b, c, d, f };
    match call(&mut Ffi, &args) {
        Some(r) => r,
        // SAFETY: the host contract, the arguments as given
        None => unsafe { crate::lle_hosts::chain_raw(tables, obj, op, a, b, c, d, f) },
    }
}

/// The FFI implementation of [`Cpp`]: the shims themselves.
#[cfg(not(test))]
pub(crate) struct Ffi;

macro_rules! shims {
    ($( fn $name:ident ( $($arg:ident : $ty:ty),* ) $(-> $ret:ty)? = $sym:ident ; )*
     rust: $( fn $rname:ident ( $($rarg:ident : $rty:ty),* ) $(-> $rret:ty)? = $rsym:path ; )*) => {
        /// The C++ shims (one statement each), and the calls that were one but are Rust's own now (`rust:`, the
        /// Rust objects of other crates the shim called: [`own`]); the fake logs both alike.
        #[allow(clippy::too_many_arguments)]
        #[cfg_attr(test, allow(dead_code))]
        pub(crate) trait Cpp {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)?; )*
            $( fn $rname(&mut self, $($rarg: $rty),*) $(-> $rret)?; )*
        }

        #[cfg(not(test))]
        mod sys {
            #[allow(unused_imports)]
            use super::*;
            extern "C" {
                $( pub fn $sym($($arg: $ty),*) $(-> $ret)?; )*
            }
        }

        #[cfg(not(test))]
        impl Cpp for Ffi {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                // SAFETY: the shim's own contract: the pointers the moved logic hands it are the C++ host's live
                // objects, as the C++ case had them
                unsafe { sys::$sym($($arg),*) }
            } )*
            $( #[allow(unused_unsafe)]
            fn $rname(&mut self, $($rarg: $rty),*) $(-> $rret)? {
                // SAFETY: as the shims': the moved logic's pointers are the live objects the C++ shim had
                unsafe { $rsym($($rarg),*) }
            } )*
        }

        #[cfg(test)]
        impl Cpp for Fake {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                let args: Vec<String> = vec![$(format!("{:?}", $arg)),*];
                $( ShimArg::fake($arg, stringify!($name), self); )*
                self.log.push(format!("{}({})", stringify!($name), args.join(", ")));
                ShimRet::from_fake(self.next(stringify!($name)))
            } )*
            $( fn $rname(&mut self, $($rarg: $rty),*) $(-> $rret)? {
                let args: Vec<String> = vec![$(format!("{:?}", $rarg)),*];
                $( ShimArg::fake($rarg, stringify!($rname), self); )*
                self.log.push(format!("{}({})", stringify!($rname), args.join(", ")));
                ShimRet::from_fake(self.next(stringify!($rname)))
            } )*
        }
    };
}

shims! {
    // UI lane round 12: the backgrounds' and edit boxes' moved host cases (lle_bg_edit.rs)
    rust:
    // UIManager.cpp's (lle_manager.rs)
    fn mouse_left_handed() -> bool = crate::lle_manager::ee_ui_mouse_left_handed;
    fn mouse_set_left_handed(left: bool) = crate::lle_manager::ee_ui_mouse_set_left_handed;
    fn mgr_create_form(m: usize, data: EeUiShimBytes) -> usize = crate::lle_hosts::hook_create_form;
    // UIControlsTable.cpp's strings (UI round 16: lle_make.rs)
    fn strings_new() -> usize = crate::lle_make::strings_new;
    fn strings_clear(strings: usize) = crate::lle_make::strings_clear;
    fn strings_resize(strings: usize, count: u32) = crate::lle_make::strings_resize;
    fn strings_count(strings: usize) -> u32 = crate::lle_make::strings_count;
    fn mgr_string_at(m: usize, id: i32, strings: usize, index: u32) = crate::lle_make::mgr_string_at;
    fn file_list_add_extension(control: usize, strings: usize, index: u32) = crate::lle_make::file_list_add_extension;
    // moved from User Interface.cpp to lle_ge.rs
    fn key_copy(key: usize) = gecalls::key_copy;
    fn form_translated_key(form: usize, repeat: i32) -> i32 = gecalls::form_translated_key;
    fn es_verify(line: u32, expression: EeUiShimText) = gecalls::es_verify;
    fn instance_reference(instance: usize) = gecalls::instance_reference;
    fn instance_dereference(instance: usize) = gecalls::instance_dereference;
    fn db_find(path: usize, directory: usize, name: EeUiShimText, file: EeUiShimPtrOut) -> i32 = gecalls::db_find;
    fn form_help_clear() = gecalls::form_help_clear;
    fn control_help_string(control: usize) -> bool = gecalls::control_help_string;
    fn event_uninitialize(event: usize) = gecalls::event_uninitialize;
    fn event_initialize(event: usize) = gecalls::event_initialize;
    fn table_bitmap_normal(t: usize, m: usize, left: f32, top: f32, right: f32, bottom: f32) -> usize = gecalls::table_bitmap_normal;
    fn table_bitmap_pressed(t: usize, m: usize, left: f32, top: f32, right: f32, bottom: f32) -> usize = gecalls::table_bitmap_pressed;
    fn table_bitmap_focused(t: usize, m: usize, left: f32, top: f32, right: f32, bottom: f32) -> usize = gecalls::table_bitmap_focused;
    // the Graphics Engine's and the files' objects (UI round 14: lle_ge.rs)
    fn hot_key_set_just_pressed(key: usize, event: usize) = gecalls::hot_key_set_just_pressed;
    fn hot_key_set_pressed(key: usize, event: usize) = gecalls::hot_key_set_pressed;
    fn hot_key_set_just_unpressed(key: usize, event: usize) = gecalls::hot_key_set_just_unpressed;
    fn hot_key_set_double_pressed(key: usize, event: usize) = gecalls::hot_key_set_double_pressed;
    fn callback_manager(callback: usize, m: usize, id: u32) -> usize = gecalls::callback_manager;
    fn callback_form(callback: usize, form: usize, id: u32) -> usize = gecalls::callback_form;
    fn mgr_rasterizer_screen(m: usize) = gecalls::mgr_rasterizer_screen;
    fn mgr_window(m: usize) -> usize = gecalls::mgr_window;
    fn window_origin_x(w: usize) -> f32 = gecalls::window_origin_x;
    fn window_origin_y(w: usize) -> f32 = gecalls::window_origin_y;
    fn window_width(w: usize) -> u32 = gecalls::window_width;
    fn window_height(w: usize) -> u32 = gecalls::window_height;
    fn mgr_blending(m: usize, source: EeUiShimULongOut, destination: EeUiShimULongOut) = gecalls::mgr_blending;
    fn mgr_texture_manager(m: usize) -> usize = gecalls::mgr_texture_manager;
    fn texture_load_ui(manager: usize, name: EeUiShimText, depth: u32, alpha: bool) -> usize = gecalls::texture_load_ui;
    fn texture_load_ui_string(manager: usize, name: usize, depth: u32, alpha: bool) -> usize = gecalls::texture_load_ui_string;
    fn bg_texture_load(record: usize, name: EeUiShimText, description: usize) -> usize = gecalls::bg_texture_load;
    fn texture_stage_alpha(t: usize, mode: u32) = gecalls::texture_stage_alpha;
    fn texture_stage_color(t: usize, mode: u32) = gecalls::texture_stage_color;
    fn texture_stage_min(t: usize, mode: u32) = gecalls::texture_stage_min;
    fn texture_stage_mag(t: usize, mode: u32) = gecalls::texture_stage_mag;
    fn texture_stage_mip(t: usize, mode: u32) = gecalls::texture_stage_mip;
    fn texture_stage_bias(t: usize, bias: f32) = gecalls::texture_stage_bias;
    fn texture_stage_address(t: usize, mode: u32) = gecalls::texture_stage_address;
    fn texture_width(t: usize) -> u32 = gecalls::texture_width;
    fn texture_height(t: usize) -> u32 = gecalls::texture_height;
    fn bitmap_new() -> usize = gecalls::bitmap_new;
    fn bitmap_set_texture(b: usize, t: usize, screen: u32) = gecalls::bitmap_set_texture;
    fn bitmap_texture(b: usize, screen: u32) -> usize = gecalls::bitmap_texture;
    fn bitmap_set_opacity(b: usize, opacity: f32) = gecalls::bitmap_set_opacity;
    fn bitmap_uvs(b: usize, uvs: EeUiShimF32Out) = gecalls::bitmap_uvs;
    fn bitmap_set_uvs(b: usize, u0: f32, v0: f32, u1: f32, v1: f32, u2: f32, v2: f32, u3: f32, v3: f32) = gecalls::bitmap_set_uvs;
    fn bitmap_stretch(b: usize, rect: usize, texture_rect: usize, screen: u32) = gecalls::bitmap_stretch;
    fn file_open(file: usize) = gecalls::file_open;
    fn file_read_count(file: usize, count: EeUiShimULongOut) -> i32 = gecalls::file_read_count;
    fn file_read(file: usize, data: EeUiShimU8Out, length: u32) -> i32 = gecalls::file_read;
    fn file_close(file: usize) = gecalls::file_close;
    fn file_delete(file: usize) = gecalls::file_delete;
    fn mgr_texture_manager_by_screen(m: usize) -> usize = gecalls::mgr_texture_manager;
    // UIComboBox.cpp's (lle_combo.rs; LLE/UI round 13: Rust writes the member)
    fn combo_set_rust(combo: usize, rust: usize) = crate::lle_hosts::chains::combo_set_rust;
    fn list_selected_color(list: usize, rgb: EeUiShimF32Out) = crate::lle_hosts::chains::list_selected_color;
    // the counted objects' Reference and Dereference (LLE/UI round 12: ee_base util refcount.rs)
    fn event_reference(event: usize) = crate::lle_hosts::chains::ref_reference;
    fn event_dereference(event: usize) = crate::lle_hosts::chains::ref_release;
    fn texture_reference(t: usize) = crate::lle_hosts::chains::ref_reference;
    fn bitmap_dereference(b: usize) = crate::lle_hosts::chains::ref_release;
    // the combo box constructor's list, label and edit calls (LLE/UI round 11: lle_chains.rs)
    fn label_set_text_line(label: usize, list: usize, line: u32) = crate::lle_hosts::chains::label_set_text_line;
    fn edit_set_text_line(edit: usize, list: usize, line: u32) = crate::lle_hosts::chains::edit_set_text_line;
    fn label_clear_text(label: usize) = crate::lle_hosts::chains::label_clear_text;
    fn edit_clear_text(edit: usize) = crate::lle_hosts::chains::edit_clear_text;
    fn label_delete_first_line(label: usize) = crate::lle_hosts::chains::label_delete_first_line;
    fn edit_delete_text(edit: usize) = crate::lle_hosts::chains::edit_delete_text;
    fn list_text(list: usize) -> usize = crate::lle_hosts::chains::list_text;
    fn list_line_count(list: usize) -> u32 = crate::lle_hosts::chains::list_line_count;
    fn list_change_selection(list: usize, index: u32, a: bool, b: bool) = crate::lle_hosts::chains::list_change_selection;
    // UIControl's once-virtual members by the kind (LLE/UI round 11: ctlslots.rs)
    fn control_translated_key(control: usize, key: usize, repeat: i32) -> i32 = crate::ctlslots::cpp::translated_key;
    fn control_mouse_left_double(control: usize) -> i32 = crate::ctlslots::cpp::mouse_left_double;
    fn control_mouse_left_up(control: usize) -> i32 = crate::ctlslots::cpp::mouse_left_up;
    fn control_mouse_left_down(control: usize) -> i32 = crate::ctlslots::cpp::mouse_left_down;
    fn control_mouse_right_up(control: usize) -> i32 = crate::ctlslots::cpp::mouse_right_up;
    fn control_mouse_right_down(control: usize) -> i32 = crate::ctlslots::cpp::mouse_right_down;
    fn control_mouse_move(control: usize, location: usize) -> i32 = crate::ctlslots::cpp::mouse_move;
    fn control_tabbed_to(control: usize) = crate::ctlslots::cpp::tabbed_to;
    fn control_tabbed_from(control: usize) = crate::ctlslots::cpp::tabbed_from;
    // the combo box's arrows (LLE/UI round 10: ProcessDown/ProcessUp no longer virtual)
    fn combo_process_down(combo: usize) = crate::direct::combo_process_arrow;
    fn combo_process_up(combo: usize) = crate::direct::combo_process_arrow;
    // the input entities, the key slots, the texts (LLE/UI round 2: their shims were one call on a Rust object)
    fn mouse_buttons_ready() -> bool = own::mouse_buttons_ready;
    // the controls table's string and its language text (LLE/UI round 5 fork D: a Rust-made handle)
    fn string_new() -> usize = own::string_new;
    fn mgr_string(m: usize, id: u32, string: usize) = own::mgr_string;
    fn mouse_swap_buttons() = own::mouse_swap_buttons;
    fn entity_value(entity: usize) -> u32 = own::entity_value;
    fn entity_just_pressed(entity: usize) -> bool = own::entity_just_pressed;
    fn entity_just_unpressed(entity: usize) -> bool = own::entity_just_unpressed;
    fn entity_just_double_pressed(entity: usize) -> bool = own::entity_just_double_pressed;
    fn control_keys_ready() -> bool = own::control_keys_ready;
    fn mouse_l_button() -> usize = own::mouse_l_button;
    fn mouse_r_button() -> usize = own::mouse_r_button;
    fn key_down_pressed() -> bool = own::key_down_pressed;
    fn key_up_pressed() -> bool = own::key_up_pressed;
    fn key_home_pressed() -> bool = own::key_home_pressed;
    fn key_end_pressed() -> bool = own::key_end_pressed;
    fn key_enter_value() -> bool = own::key_enter_value;
    fn text_copy_fg(to: usize, from: usize) = own::text_copy_fg;
    fn text_copy_bg(to: usize, from: usize) = own::text_copy_bg;
    fn text_copy_transparent(to: usize, from: usize) = own::text_copy_transparent;
    fn text_fg_red(text: usize) -> f32 = own::text_fg_red;
    fn text_fg_green(text: usize) -> f32 = own::text_fg_green;
    fn text_fg_blue(text: usize) -> f32 = own::text_fg_blue;
    // ui13a: the key predicates (lle_control.rs key_pressed)
    fn entity_long_value(entity: usize) -> i32 = own::entity_long_value;
    fn num_lock_off() -> bool = own::num_lock_off;
    // the keyboard's and mouse's entities into the key slots (LLE/UI round 3: gISKeyboard, gISMouse are ee_base's)
    fn mouse_button_fetch(which: u32, button: u32) = own::mouse_button_fetch;
    fn form_fetch_tab_key() = own::form_fetch_tab_key;
    fn form_fetch_shift_key() = own::form_fetch_shift_key;
    fn control_key_fetch(slot: u32, code: u32) = own::control_key_fetch;
    fn keyboard_entity(key: u32, out: EeUiShimPtrOut) = own::keyboard_entity;
    // the controls' button-down members (their records', lle_hosts.rs fields)
    fn control_left_down(control: usize) -> bool = crate::lle_hosts::control_left_down;
    fn control_right_down(control: usize) -> bool = crate::lle_hosts::control_right_down;
    fn control_set_left_down(control: usize, down: bool) = crate::lle_hosts::control_set_left_down;
    fn control_set_right_down(control: usize, down: bool) = crate::lle_hosts::control_set_right_down;
    // the manager's UI lock (TSScheduler::CreateCriticalSection: ee_base's section)
    fn lock_create(lock: EeUiShimPtrOut) -> bool = own::lock_create;
    // the forms', managers' and controls' chains of forwarders (LLE/UI round 2 pass 2: lle_chains.rs)
    fn mgr_screen(m: usize) -> u32 = crate::lle_hosts::chains::mgr_screen;
    // UIControl's IME virtuals: the edit box's override, else the base's (LLE/UI round 3 pass 2)
    fn control_ime_result(control: usize, text: usize) = crate::lle_hosts::chains::control_ime_result;
    fn control_ime_change(control: usize, text: usize, attributes: usize, cursor: u32) -> i32 = crate::lle_hosts::chains::control_ime_change;
    fn form_screen(form: usize) -> u32 = crate::lle_hosts::chains::form_screen;
    fn mgr_ui_depth(m: usize) -> u32 = crate::lle_hosts::chains::mgr_ui_depth;
    fn mgr_form_by_id(m: usize, id: u32) -> usize = crate::lle_hosts::chains::mgr_form_by_id;
    fn mgr_add_form(m: usize, form: usize) = crate::lle_hosts::chains::mgr_add_form;
    fn form_add_event(form: usize, id: u32, kind: u32) = crate::lle_hosts::chains::form_add_event;
    fn form_keyboard_captured(form: usize) -> usize = crate::lle_hosts::chains::form_keyboard_captured;
    fn form_enable_group0(form: usize) = crate::lle_hosts::chains::form_enable_group0;
    fn form_add_database_control(form: usize, index: u32) = crate::lle_hosts::chains::form_add_database_control;
    fn control_rect(control: usize, rect: EeUiShimF32Out) = crate::lle_hosts::chains::control_rect;
    fn control_mouse_x(control: usize) -> f32 = crate::lle_hosts::chains::control_mouse_x;
    fn control_mouse_y(control: usize) -> f32 = crate::lle_hosts::chains::control_mouse_y;
    fn control_width(control: usize) -> u32 = crate::lle_hosts::chains::control_width;
    fn form_scaled_manager_bitmap(form: usize, index: u32, left: f32, top: f32, right: f32, bottom: f32) -> usize = crate::lle_hosts::chains::form_scaled_manager_bitmap;
    fn edit_form_mouse_x(edit: usize) -> f32 = crate::lle_hosts::chains::control_mouse_x;
    fn edit_form_mouse_y(edit: usize) -> f32 = crate::lle_hosts::chains::control_mouse_y;
    fn table_string_begin(t: usize) -> i32 = crate::lle_hosts::chains::table_string_begin;
    fn table_string_end(t: usize) -> i32 = crate::lle_hosts::chains::table_string_end;
    fn table_get(index: u32) -> usize = crate::lle_hosts::chains::table_get;
    fn table_add_event(table: usize, id: u32, kind: u32) = crate::lle_hosts::chains::table_add_event;
    fn db_fonts(file: usize, m: usize) -> i32 = crate::lle_hosts::chains::db_fonts;
    fn db_forms(file: usize, m: usize) -> i32 = crate::lle_hosts::chains::db_forms;
    fn db_backgrounds(file: usize) -> i32 = crate::lle_hosts::chains::db_backgrounds;
    fn db_create_backgrounds(m: usize) = crate::lle_hosts::chains::db_create_backgrounds;
    fn db_controls(file: usize, m: usize) = crate::lle_hosts::chains::db_controls;
    fn db_control_events(file: usize) = crate::lle_hosts::chains::db_control_events;
    fn db_form_events(file: usize, m: usize) = crate::lle_hosts::chains::db_form_events;
    fn db_hot_keys(file: usize) = crate::lle_hosts::chains::db_hot_keys;
    fn db_remove_controls() = crate::lle_hosts::chains::db_remove_controls;
    fn db_remove_backgrounds() = crate::lle_hosts::chains::db_remove_backgrounds;
    fn db_remove_fonts() = crate::lle_hosts::chains::db_remove_fonts;
    fn combo_part(combo: usize, part: u32) -> usize = crate::lle_hosts::chains::combo_part;
    fn combo_base_set_rect(combo: usize, text_box: usize, drop: usize) = crate::lle_hosts::chains::combo_base_set_rect;
    fn list_scroll_bar(list: usize) -> usize = crate::lle_hosts::chains::list_scroll_bar;
    fn list_selection(list: usize, selection: EeUiShimULongOut) -> i32 = crate::lle_hosts::chains::list_selection;
    fn list_set_scroll_bg_opacity(list: usize, opacity: f32) = crate::lle_hosts::chains::list_set_scroll_bg_opacity;
    fn list_set_scroll_bg_color(list: usize, red: f32, green: f32, blue: f32) = crate::lle_hosts::chains::list_set_scroll_bg_color;
    fn radio_set_down_unchecked(control: usize, bitmap: usize) = crate::lle_hosts::chains::radio_set_down_unchecked;
    fn radio_set_down_checked(control: usize, bitmap: usize) = crate::lle_hosts::chains::radio_set_down_checked;
    fn radio_set_up_checked(control: usize, bitmap: usize) = crate::lle_hosts::chains::radio_set_up_checked;
    fn label_text(label: usize) -> usize = crate::lle_hosts::chains::label_text;
    fn edit_text(edit: usize) -> usize = crate::lle_hosts::chains::edit_text;
    // UIControl's virtuals that only toolkit classes overrode, by the control's kind (LLE/UI round 3)
    fn control_ime_close(control: usize) -> i32 = crate::lle_hosts::chains::control_ime_close;
    // the edit box's lines (GELine: lle_hosts.rs ge)
    fn line_new_black() -> usize = crate::lle_hosts::ge::line_new_black;
    fn line_new() -> usize = crate::lle_hosts::ge::line_new;
    fn control_ime_open(control: usize) -> i32 = crate::lle_hosts::chains::control_ime_open;
    fn control_set_bg_opacity(control: usize, opacity: f32) = crate::lle_hosts::chains::control_set_bg_opacity;
    fn control_set_bg_color(control: usize, red: f32, green: f32, blue: f32) = crate::lle_hosts::chains::control_set_bg_color;
    // the toolkit's parts made by the controls table's makers (LLE/UI round 5: lle_hosts.rs makers)
    fn combo_new_drop(combo: usize, normal: usize, pressed: usize, left: f32, top: f32, right: f32, bottom: f32) -> usize = crate::lle_hosts::makers::combo_new_drop;
    fn combo_new_label(combo: usize, font: usize, left: f32, top: f32, right: f32, bottom: f32, border: u32) -> usize = crate::lle_hosts::makers::combo_new_label;
    fn combo_new_edit(combo: usize, font: usize, max_chars: u32, left: f32, top: f32, right: f32, bottom: f32, border: u32) -> usize = crate::lle_hosts::makers::combo_new_edit;
    fn combo_new_list(combo: usize, data: usize, font: usize, left: f32, top: f32, right: f32, bottom: f32, border: u32) -> usize = crate::lle_hosts::makers::combo_new_list;
    fn edit_scroll_bar_new(edit: usize, x: f32, y: f32, length: f32) -> usize = crate::lle_hosts::makers::edit_scroll_bar_new;
}

/// The `rust:` part's calls on the Graphics Engine's and the files' objects (UI round 14).
#[cfg(not(test))]
#[path = "lle_ge.rs"]
pub mod gecalls;

/// The calls of `shims!`'s `rust:` part: what their C++ shims called, Rust's own (the input entities are ee_base's
/// records, a `GEText`'s only member is ee_render's text, the key slots are [`crate::lle_control`]'s).
#[cfg(not(test))]
pub(crate) mod own {

    use ee_base::input::ffi::{self as input, EeInputEntity};
    use ee_render::ge::smallobj::{self as ge, EeGeText};

    use crate::lle_control::{ee_ui_key_pressed, ee_ui_key_slot, key, key_slot_at, EeUiKey, EeUiKeyPress};

    fn entity(e: usize) -> *const EeInputEntity {
        e as *const EeInputEntity
    }
    /// `new UWideString` (the controls table's string; its TblStringDelete frees it: ee_render cppobj.rs owned).
    pub(super) fn string_new() -> usize {
        ee_render::ge::cppobj::owned::wstr_new_default()
    }
    /// `UResourceFile::Assign`: `*string = text`.
    unsafe extern "C" fn assign_text(target: *mut core::ffi::c_void, text: *const core::ffi::c_char) {
        // SAFETY: the record handed to `mgr_string`; a C string
        unsafe { ee_base::ustring::ee_uwstring_assign_text(target as *mut ee_base::ustring::EeUWideString, text) };
    }
    /// `m->GetStringTable()->GetString(id, *string)` (`UResourceFile::GetString` reads no member: the language
    /// table's string `(uint16_t)(long)id`, the string untouched when it is missing).
    pub(crate) fn mgr_string(_m: usize, id: u32, string: usize) {
        if string == 0 {
            return;
        }
        // SAFETY: a live UWideString (a handle), assigned by `assign_text`
        unsafe {
            let rec = (*(string as *const ee_base::ustring::EeUWideStringObj)).rec;
            ee_base::util::strings::ee_util_resource_string_get(id as i32 as u16, assign_text, rec.cast());
        }
    }
    pub(super) fn entity_value(e: usize) -> u32 {
        input::ee_input_entity_value(entity(e)) as u32
    }
    pub(super) fn entity_long_value(e: usize) -> i32 {
        input::ee_input_entity_value(entity(e))
    }
    pub(super) fn entity_just_pressed(e: usize) -> bool {
        input::ee_input_entity_just_pressed(entity(e))
    }
    pub(super) fn entity_just_unpressed(e: usize) -> bool {
        input::ee_input_entity_just_unpressed(entity(e))
    }
    pub(super) fn entity_just_double_pressed(e: usize) -> bool {
        input::ee_input_entity_just_double_pressed(entity(e))
    }

    /// `UIForm::GetNumLockOff`: Num Lock not toggled on.
    pub(super) fn num_lock_off() -> bool {
        use ee_base::plat_sdl::exports::PlatKeyIsToggled;
        const VK_NUMLOCK: u32 = 0x90;
        // SAFETY: the platform's query, no arguments to keep alive
        unsafe { PlatKeyIsToggled(VK_NUMLOCK) == 0 }
    }

    // the shared keys' slots (`UIControl::Key`)
    pub(super) fn control_keys_ready() -> bool {
        key(EeUiKey::Space) != 0
    }
    pub(super) fn mouse_buttons_ready() -> bool {
        key(EeUiKey::LeftMouse) != 0
    }
    pub(super) fn mouse_l_button() -> usize {
        key(EeUiKey::LeftMouse)
    }
    pub(super) fn mouse_r_button() -> usize {
        key(EeUiKey::RightMouse)
    }
    /// The left-handed mouse's swap of the two buttons' entities.
    pub(super) fn mouse_swap_buttons() {
        // SAFETY: two distinct live slots
        unsafe { core::ptr::swap(ee_ui_key_slot(EeUiKey::LeftMouse), ee_ui_key_slot(EeUiKey::RightMouse)) }
    }
    pub(super) fn key_down_pressed() -> bool {
        ee_ui_key_pressed(EeUiKeyPress::Down)
    }
    pub(super) fn key_up_pressed() -> bool {
        ee_ui_key_pressed(EeUiKeyPress::Up)
    }
    pub(super) fn key_home_pressed() -> bool {
        ee_ui_key_pressed(EeUiKeyPress::Home)
    }
    pub(super) fn key_end_pressed() -> bool {
        ee_ui_key_pressed(EeUiKeyPress::End)
    }
    pub(super) fn key_enter_value() -> bool {
        entity_value(key(EeUiKey::Enter)) != 0
    }

    /// `gISKeyboard->GetEntity(code, UIControl::Key(slot))` (a slot of [`EeUiKey`]'s order).
    pub(super) fn control_key_fetch(slot: u32, code: u32) {
        // SAFETY: the key slot lives for the process
        unsafe { crate::lle_hosts::input::keyboard_entity(code, key_slot_at(slot)) };
    }
    /// `gISMouse->GetEntity(button, UIControl::Key(LeftMouse + which))`.
    pub(super) fn mouse_button_fetch(which: u32, button: u32) {
        // SAFETY: as control_key_fetch's
        unsafe { crate::lle_hosts::input::mouse_entity(button, key_slot_at(EeUiKey::LeftMouse as u32 + which)) };
    }
    /// `gISKeyboard->GetEntity(kKeyTab, UIControl::Key(Tab))`.
    pub(super) fn form_fetch_tab_key() {
        control_key_fetch(EeUiKey::Tab as u32, 0x0f);
    }
    /// `gISKeyboard->GetEntity(kKeyShift, UIControl::Key(Shift))`.
    pub(super) fn form_fetch_shift_key() {
        control_key_fetch(EeUiKey::Shift as u32, 0xe1);
    }
    /// `gISKeyboard->GetEntity(key, *out)`.
    ///
    /// # Safety
    /// `out` a live pointer.
    pub(super) unsafe fn keyboard_entity(key: u32, out: super::EeUiShimPtrOut) {
        // SAFETY: the contract
        unsafe { crate::lle_hosts::input::keyboard_entity(key, out.0.cast()) };
    }

    /// `TSScheduler::CreateCriticalSection(*lock)`: a new section (always made).
    ///
    /// # Safety
    /// `lock` is a live out pointer.
    pub(super) unsafe fn lock_create(lock: super::EeUiShimPtrOut) -> bool {
        // SAFETY: the contract
        unsafe { *lock.0 = ee_base::ts::ee_ts_section_new() as usize };
        true
    }

    /// A C++ `GEText*`'s text (the class's one member).
    ///
    /// # Safety
    /// `text` is a live `GEText`.
    unsafe fn text(text: usize) -> *mut EeGeText {
        // SAFETY: the contract
        unsafe { *(text as *const *mut EeGeText) }
    }
    /// # Safety
    /// `t` is a live `GEText`.
    unsafe fn fg(t: usize, i: usize) -> f32 {
        // SAFETY: the contract; the colour's three floats
        unsafe { *ge::ee_ge_text_color(text(t), true).add(i) }
    }
    /// # Safety
    /// `t` is a live `GEText`.
    pub(super) unsafe fn text_fg_red(t: usize) -> f32 {
        // SAFETY: the contract
        unsafe { fg(t, 0) }
    }
    /// # Safety
    /// `t` is a live `GEText`.
    pub(super) unsafe fn text_fg_green(t: usize) -> f32 {
        // SAFETY: the contract
        unsafe { fg(t, 1) }
    }
    /// # Safety
    /// `t` is a live `GEText`.
    pub(super) unsafe fn text_fg_blue(t: usize) -> f32 {
        // SAFETY: the contract
        unsafe { fg(t, 2) }
    }
    /// # Safety
    /// `to` and `from` are live `GEText`s.
    unsafe fn copy_color(to: usize, from: usize, foreground: bool) {
        // SAFETY: the contract; each colour three floats
        unsafe {
            core::ptr::copy(ge::ee_ge_text_color(text(from), foreground), ge::ee_ge_text_color(text(to), foreground), 3)
        }
    }
    /// `to->SetFgColor(from->GetFgColor())`.
    ///
    /// # Safety
    /// `to` and `from` are live `GEText`s.
    pub(super) unsafe fn text_copy_fg(to: usize, from: usize) {
        // SAFETY: the contract
        unsafe { copy_color(to, from, true) }
    }
    /// `to->SetBgColor(from->GetBgColor())`.
    ///
    /// # Safety
    /// `to` and `from` are live `GEText`s.
    pub(super) unsafe fn text_copy_bg(to: usize, from: usize) {
        // SAFETY: the contract
        unsafe { copy_color(to, from, false) }
    }
    /// `to->SetIsTransparent(from->GetIsTransparent())`.
    ///
    /// # Safety
    /// `to` and `from` are live `GEText`s.
    pub(super) unsafe fn text_copy_transparent(to: usize, from: usize) {
        // SAFETY: the contract
        unsafe { ge::ee_ge_text_set_transparent(text(to), ge::ee_ge_text_transparent(text(from))) }
    }
}
