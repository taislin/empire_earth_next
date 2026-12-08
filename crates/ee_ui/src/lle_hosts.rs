//! The toolkit's C++ hosts as Rust tables (UI lane round 14): each Rust object calls out through a host
//! (`EeUiHostFn`: the object, the op, four numbers and the float buffer); the host is a chain of tables, each of
//! which names, per op, the one-statement C++ shim of the op's case (`EE_UI_CASE` / `EE_UI_VOID` in
//! `lle/UIShims.h`, `ee_uicpp_*` in `src/Low-Level Engine/User Interface`). The C++ op switches (`UIControl::HostOp`,
//! `UIObjHost::Base`, ...) are gone; a multi-call case is a Rust function over the shims.
//!
//! A table answers `None` for an op that is not its; the host answers 0 when no table of its chain has the op (what
//! the C++ switches' `default` did). The chain's order is the C++ hosts' (`UIObjHost::Base`, then `Media`, then
//! `Part`, then the class's own cases).

#![cfg_attr(test, allow(dead_code, unused_macros, unused_imports))]

use core::ffi::c_void;
use std::sync::OnceLock;

use crate::obj::EeUiOp;

/// Game-layer callbacks registered by `ee_game::screens::ui_manager_ffi` when `UIManager` is constructed.
#[derive(Copy, Clone)]
pub struct ManagerHooks {
    pub create_background: unsafe fn(manager: usize, table: usize) -> usize,
    pub create_control: unsafe fn(manager: usize, table: usize) -> usize,
    pub create_form: unsafe fn(manager: usize, data: usize) -> usize,
    pub update_keyboard: unsafe fn(manager: usize) -> isize,
    pub update_mouse: unsafe fn(manager: usize, x: f32, y: f32) -> isize,
    /// The game's form manager `m` (not the post-game summary's) deleted by its kind (`UIForm::SetFormManager`'s and
    /// the form's destructor's; ee_game screens form_managers.rs).
    pub form_manager_delete: unsafe fn(m: usize),
    /// `EEDbFindFile(path, name, out)`: the db table's text form served as a memory file (ee_game gamecpp
    /// db_text.rs; `name` NUL-terminated, `out` the file pointer written).
    pub db_find_file: unsafe fn(path: *mut c_void, name: *const core::ffi::c_char, out: *mut *mut c_void) -> i32,
}

static MANAGER_HOOKS: OnceLock<ManagerHooks> = OnceLock::new();

/// Registers the game's `UIManager` callbacks (called once on `UIManager` construction).
pub fn register_manager_hooks(hooks: ManagerHooks) {
    let _ = MANAGER_HOOKS.set(hooks);
}

pub(crate) fn hooks() -> &'static ManagerHooks {
    MANAGER_HOOKS.get().expect("ee_ui manager hooks not registered")
}

#[cfg(not(test))]
fn hook_create_background(o: *mut c_void, a: isize, _: isize, _: isize, _: isize, _: &mut [f32]) -> isize {
    // SAFETY: registered hook and live manager/table pointers
    unsafe { (hooks().create_background)(o as usize, a as usize) as isize }
}

#[cfg(not(test))]
pub(crate) fn hook_create_control(o: *mut c_void, _: isize, _: isize, _: isize, d: isize, _: &mut [f32]) -> isize {
    // SAFETY: registered hook and live manager/table pointers
    unsafe { (hooks().create_control)(d as usize, o as usize) as isize }
}

#[cfg(not(test))]
pub(crate) fn hook_create_form(m: usize, data: crate::lle_cpp::EeUiShimBytes) -> usize {
    // SAFETY: registered hook and live manager/form-data pointers
    unsafe { (hooks().create_form)(m, data.ptr as usize) }
}

#[cfg(not(test))]
pub(crate) fn hook_update_keyboard(o: *mut c_void, _: isize, _: isize, _: isize, _: isize, _: &mut [f32]) -> isize {
    // SAFETY: registered hook and live manager pointer
    unsafe { (hooks().update_keyboard)(o as usize) }
}

#[cfg(not(test))]
pub(crate) fn hook_update_mouse(o: *mut c_void, _: isize, _: isize, _: isize, _: isize, f: &mut [f32]) -> isize {
    // SAFETY: registered hook and live manager pointer
    unsafe { (hooks().update_mouse)(o as usize, f[0], f[1]) }
}

/// A table: the op's answer, `None` when the op is not the table's.
pub(crate) type Table = fn(*mut c_void, EeUiOp, isize, isize, isize, isize, &mut [f32]) -> Option<isize>;

/// The answer of the first table of `tables` that has `op` (0 when none has it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn chain(
    tables: &[Table],
    o: *mut c_void,
    op: EeUiOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    f: &mut [f32],
) -> isize {
    for t in tables {
        if let Some(r) = t(o, op, a, b, c, d, f) {
            return r;
        }
    }
    0
}

/// FFI entry into [`chain`]: turns a raw float pointer into a slice once at the boundary.
///
/// # Safety
/// The host contract: `o` the live object of the tables' class, `f` NULL or the op's live floats.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn chain_raw(
    tables: &[Table],
    o: *mut c_void,
    op: EeUiOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    f: *mut f32,
) -> isize {
    let len = if op.is_wide() { 12 } else { 4 };
    // SAFETY: the host contract
    let buf = if f.is_null() { &mut [][..] } else { unsafe { core::slice::from_raw_parts_mut(f, len) } };
    chain(tables, o, op, a, b, c, d, buf)
}

/// Tables of shims: `name { Op => r shim, Op => v shim, Op => x rust_fn, }`; `r` answers the shim's number, `v`
/// calls a void shim and answers 0, `x` calls a Rust function of the table's arguments (a multi-call case).
macro_rules! tables {
    ($( $(#[$m:meta])* $name:ident { $( $op:ident => $kind:ident $sym:path, )* } )*) => {$(
        $(#[$m])*
        #[cfg(not(test))]
        #[allow(clippy::too_many_arguments, unused_variables)]
        pub(crate) fn $name(
            o: *mut c_void,
            op: EeUiOp,
            a: isize,
            b: isize,
            c: isize,
            d: isize,
            f: &mut [f32],
        ) -> Option<isize> {
            Some(match op {
                $( EeUiOp::$op => tables!(@call $kind $sym, o, a, b, c, d, f), )*
                _ => return None,
            })
        }
    )*};
    (@call r $sym:path, $($x:ident),*) => { $sym($($x),*) };
    (@call v $sym:path, $($x:ident),*) => {{ $sym($($x),*); 0 }};
    (@call x $sym:path, $($x:ident),*) => { $sym($($x),*) };
}

/// The ops that were C++ chains of non-virtual forwarders, made through [`crate::direct`] (LLE/UI round 2, pass 2).
#[cfg(not(test))]
#[path = "lle_chains.rs"]
pub(crate) mod chains;
include!("lle_hosts_tables.rs");

/// `UIObjHost::Base`'s Enter and Space key ops (a: bit 0 Enter, else Space; a < 2 just pressed, else just released).
#[cfg(not(test))]
fn base_key(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::lle_control::{key, EeUiKey};
    use crate::lle_cpp::Cpp;
    let k = key(if a & 1 != 0 { EeUiKey::Enter } else { EeUiKey::Space });
    let mut cpp = crate::lle_cpp::Ffi;
    (if a < 2 { cpp.entity_just_pressed(k) } else { cpp.entity_just_unpressed(k) }) as isize
}

/// `CreateBackgrounds`' background for the entry `a` on the form `b` (texture description `c`): the entry's type's
/// class (`UIBackgroundType`), a tiled one with its tiling and, stretched, its across and down percents; another
/// type the manager's user-defined background.
#[cfg(not(test))]
fn bgt_make(o: *mut c_void, a: isize, b: isize, c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::ids::UITiling as T;
    // SAFETY: the host contract
    let e = unsafe { *(a as *const crate::bgtableobj::EeUiBgTableFields) };
    let mut f = [0.0f32; 4];
    let tiled = |tiling: T, across: f32, down: f32| {
        // SAFETY: the host contract
        unsafe { crate::lle_cpp::gecalls::bgt_make_rust(1, a, b, c, tiling as isize, across, down) }
    };
    // SAFETY: the host contract
    unsafe {
        match e.mBackgroundType {
            0 => crate::lle_cpp::gecalls::bgt_make_rust(0, a, b, c, 0, 0.0, 0.0),
            1 => tiled(T::kTilingBoth, 0.0, 0.0),
            2 => crate::lle_cpp::gecalls::bgt_make_rust(2, a, b, c, 0, 0.0, 0.0),
            3 => tiled(T::kTilingLeftRight, 0.0, 0.0),
            4 => tiled(T::kTilingTopBottom, 0.0, 0.0),
            5 => tiled(T::kTilingStretched, e.mTileWidthPercent, e.mTileHeightPercent),
            _ => hook_create_background(o, a, b, c, 0, &mut f),
        }
    }
}

/// The combo box's `ComboQuery` (`a`: the query in the top 8 bits, its argument below) and `ComboAct` (`a` the
/// action, `b`, `c`, `d`, `f` its arguments): one shim each; 0 for one that has none.
#[cfg(not(test))]
fn combo_query(o: *mut c_void, a: isize, b: isize, c: isize, d: isize, f: &mut [f32]) -> isize {
    combo_shim(combo_query_shim(a >> 24), o, a & 0xff_ffff, b, c, d, f)
}

/// See [`combo_query`].
#[cfg(not(test))]
fn combo_act(o: *mut c_void, a: isize, b: isize, c: isize, d: isize, f: &mut [f32]) -> isize {
    use crate::comboobj::EeUiComboAct as A;
    let shim = match a {
        x if x == A::ListChangeSelection as isize => X(chains::combo_a_list_change_selection),
        x if x == A::ListInsertLine as isize => X(chains::combo_a_list_insert_line),
        x if x == A::ListDeleteLine as isize => X(chains::combo_a_list_delete_line),
        x if x == A::ListDeleteAll as isize => X(chains::combo_a_list_delete_all),
        x if x == A::ListChangeWidth as isize => X(chains::combo_a_list_change_width),
        x if x == A::PartMouseDown as isize => X(chains::combo_a_part_mouse_down),
        x if x == A::PartMouseUp as isize => X(chains::combo_a_part_mouse_up),
        x if x == A::PartMouseMove as isize => X(chains::combo_a_part_mouse_move),
        x if x == A::ListWheel as isize => X(chains::combo_a_list_wheel),
        x if x == A::PartUpdateKeyboard as isize => X(chains::combo_a_part_update_keyboard),
        x if x == A::PartTranslatedKey as isize => X(chains::combo_a_part_translated_key),
        x if x == A::PartSetRectangle as isize => X(chains::combo_a_part_set_rectangle),
        x if x == A::PartSetLocation as isize => X(chains::combo_a_part_set_location),
        x if x == A::PartCopyData as isize => X(chains::combo_a_part_copy_data),
        x if x == A::BaseCopyData as isize => X(chains::combo_a_base_copy_data),
        x if x == A::SetPopup as isize => X(chains::combo_a_set_popup),
        x if x == A::SetDirty as isize => X(chains::combo_a_set_dirty),
        x if x == A::SetRectangle as isize => X(chains::obj_virt_set_rectangle),
        x if x == A::BaseSetRectangle as isize => X(chains::combo_a_base_set_rectangle),
        x if x == A::BaseSetLocation as isize => X(chains::combo_a_base_set_location),
        x if x == A::SetAlwaysDirty as isize => X(chains::combo_a_set_always_dirty),
        x if x == A::Fire as isize => X(chains::combo_a_fire),
        x if x == A::CaptureMouse as isize => X(chains::combo_a_capture_mouse),
        x if x == A::CaptureKeyboard as isize => X(chains::combo_a_capture_keyboard),
        x if x == A::ReleaseMouse as isize => X(chains::combo_a_release_mouse),
        x if x == A::ReleaseKeyboard as isize => X(chains::ctl_release_keyboard),
        x if x == A::OpenList as isize => X(chains::combo_a_open_list),
        x if x == A::CloseList as isize => X(chains::combo_a_close_list),
        x if x == A::AddString as isize => X(chains::combo_a_add_string),
        x if x == A::ChangeSelection as isize => X(chains::combo_a_change_selection),
        _ => None,
    };
    combo_shim(shim, o, a, b, c, d, f)
}

/// The shim of a combo box query.
#[cfg(not(test))]
fn combo_query_shim(q: isize) -> Option<ComboShim> {
    use crate::comboobj::EeUiComboQuery as Q;
    match q {
        x if x == Q::RectOf as isize => X(chains::combo_q_rect_of),
        x if x == Q::TextBoxBorder as isize => X(chains::combo_q_text_box_border),
        x if x == Q::LineCount as isize => X(chains::combo_q_line_count),
        x if x == Q::Line as isize => X(chains::combo_q_line),
        x if x == Q::LineHeight as isize => X(chains::combo_q_line_height),
        x if x == Q::ListBorder as isize => X(chains::combo_q_list_border),
        x if x == Q::ListScrollBarCaptured as isize => X(chains::combo_q_list_scroll_bar_captured),
        x if x == Q::WindowHeight as isize => X(crate::lle_cpp::gecalls::combo_q_window_height),
        x if x == Q::EditText as isize => X(chains::combo_q_edit_text),
        x if x == Q::TabbingOn as isize => X(chains::combo_q_tabbing_on),
        x if x == Q::TabStop as isize => X(chains::combo_q_tab_stop),
        x if x == Q::HasMouseCapture as isize => X(chains::combo_q_has_mouse_capture),
        _ => None,
    }
}

/// A combo box shim: a Rust op.
#[cfg(not(test))]
#[derive(Clone, Copy)]
enum ComboShim {
    /// A Rust op of [`chains`].
    X(fn(*mut c_void, isize, isize, isize, isize, &mut [f32]) -> isize),
}

#[cfg(not(test))]
#[allow(non_snake_case)]
fn X(f: fn(*mut c_void, isize, isize, isize, isize, &mut [f32]) -> isize) -> Option<ComboShim> {
    Some(ComboShim::X(f))
}

/// Calls the shim (0 for none or a void one).
#[cfg(not(test))]
fn combo_shim(s: Option<ComboShim>, o: *mut c_void, a: isize, b: isize, c: isize, d: isize, f: &mut [f32]) -> isize {
    match s {
        Some(ComboShim::X(x)) => x(o, a, b, c, d, f),
        None => 0,
    }
}

/// The manager's form calls (`b`: managerobj.rs F_OPEN .. F_DELETE) -> the call's result (0 for the void ones).
#[cfg(not(test))]
fn mgr_form_call(o: *mut c_void, a: isize, b: isize, c: isize, d: isize, f: &mut [f32]) -> isize {
    use crate::formobj::EeUiFormSlot as S;
    // the form a's once-virtual members by its kind (formobj.rs EeUiForm::virt), its clears, its delete (C++)
    let slot = match b {
        0 => S::Open,
        1 => S::Close,
        2 => S::Activate,
        3 => S::Deactivate,
        4 => return chains::mgr_form_clear_clips(o, a, b, c, d, f),
        5 => return chains::mgr_form_all_dirty(o, a, b, c, d, f),
        6 => S::CopyData,
        7 => S::DrawPolygons,
        8 => S::DrawText,
        9 => S::UpdateKeyboard,
        10 => S::UpdateMouse,
        _ => {
            // SAFETY: the host contract: `a` is a live Rust-allocated `UIForm*`
            unsafe { crate::formobj::drop_form(a as *mut c_void) };
            return 0;
        }
    };
    // SAFETY: the host contract: `a` a live form
    let r = unsafe { crate::formobj::ee_ui_form_virtual(a as *mut c_void, slot, 0, 0, core::ptr::null_mut()) };
    if b >= 6 {
        r
    } else {
        0
    }
}

/// The manager's form calls with a rectangle or a point in `f` (`b`: managerobj.rs R_ADD_DIRTY .. R_MOUSE_LOCATION).
#[cfg(not(test))]
fn mgr_form_rect_call(_o: *mut c_void, a: isize, b: isize, _c: isize, _d: isize, f: &mut [f32]) -> isize {
    use crate::formobj::EeUiFormCall as F;
    // the form a's non-virtual calls (chains.rs), its virtual RelayoutForm a shim
    let call = match b {
        0 => F::AddDirtyRectangle,
        1 => F::RedrawIntersectControls,
        2 => F::AddClipRectangle,
        3 => {
            let ptr = if f.is_empty() { core::ptr::null_mut() } else { f.as_mut_ptr() };
            // SAFETY: the host contract: `a` a live form, `f` its rectangle
            unsafe {
                crate::formobj::ee_ui_form_virtual(
                    a as *mut c_void,
                    crate::formobj::EeUiFormSlot::RelayoutForm,
                    0,
                    0,
                    ptr,
                )
            };
            return 0;
        }
        _ => F::UpdateMouseLocation,
    };
    chains::form_floats(a, call, f);
    0
}

/// The manager's IME calls on form `a` (`b` a manager_media.rs `ImeCall`, `c` its argument) -> the form's result
/// (`UIForm::AddIMEResultString`, `ChangeIMECompositionString`, `CloseIMECompositionString`, `OpenIMECompositionString`).
#[cfg(not(test))]
fn mgr_form_ime(_o: *mut c_void, a: isize, b: isize, c: isize, _d: isize, _f: &mut [f32]) -> isize {
    // the form's IME members (no class overrides them): its pass to the control holding the keyboard
    let form = a as *mut c_void;
    let none = core::ptr::null();
    // SAFETY: the host contract: `a` is a live form; `c` the result string or the composition
    unsafe {
        match b {
            0 => {
                crate::lle_form::ee_ui_form_pass_to_keyboard(form, 0, c as *const c_void, none, 0);
                0
            }
            #[allow(clippy::unnecessary_cast)]
            1 => {
                let k = &*(c as *const crate::managerobj::EeUiImeComposition);
                crate::lle_form::ee_ui_form_pass_to_keyboard(form, 1, k.string, k.attributes, k.cursor as u32) as isize
            }
            2 => crate::lle_form::ee_ui_form_pass_to_keyboard(form, 2, none, none, 0) as isize,
            _ => crate::lle_form::ee_ui_form_pass_to_keyboard(form, 3, none, none, 0) as isize,
        }
    }
}

/// The form's temporary hot key (AddHotKey's): made, on the form, its key `a` -> the hot key.
#[cfg(not(test))]
fn form_hot_key_temp(o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, f: &mut [f32]) -> isize {
    let k = crate::lle_make::hot_key_new() as isize;
    chains::form_hot_key_set_form(o, k, 0, 0, 0, f);
    chains::form_hot_key_set_key(o, k, a, 0, 0, f);
    k
}

/// The keyboard's input entity for key `a` (NULL when it has none).
#[cfg(not(test))]
fn form_key_entity(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    let mut e: *mut c_void = core::ptr::null_mut();
    // SAFETY: the slot is live for the call
    unsafe { input::keyboard_entity(a as u32, &mut e) };
    e as isize
}

/// The mouse's input entity for button `a` (NULL when it has none).
#[cfg(not(test))]
fn form_mouse_entity(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    let mut e: *mut c_void = core::ptr::null_mut();
    // SAFETY: the slot is live for the call
    unsafe { input::mouse_entity(a as u32, &mut e) };
    e as isize
}

/// The edit and list boxes' key questions (`EditKey`, edit_keys.rs' numbering): UIControl's key predicates, Control's
/// and Backspace's values, Enter's and the keypad Enter's presses; false for another number.
#[cfg(not(test))]
fn ui_key(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::lle_control::{ee_ui_key_pressed, key, EeUiKey as K, EeUiKeyPress as P};
    use crate::lle_cpp::Cpp;
    let mut c = crate::lle_cpp::Ffi;
    let p = |w: P| ee_ui_key_pressed(w);
    (match a {
        0 => p(P::Shift),
        1 => c.entity_value(key(K::Control)) != 0,
        2 => c.entity_value(key(K::BackSpace)) != 0,
        3 => p(P::Delete),
        4 => p(P::Right),
        5 => p(P::Left),
        6 => p(P::Home),
        7 => p(P::End),
        8 => p(P::Up),
        9 => p(P::Down),
        10 => p(P::Enter),
        11 => p(P::Cut),
        12 => p(P::Copy),
        13 => p(P::Paste),
        17 => c.entity_just_pressed(key(K::Enter)),
        18 => c.entity_just_pressed(key(K::NumEnter)),
        _ => false,
    }) as isize
}

/// The edit box's paste text (`PlatClipboardGetText`'s copy, kept until the next ask, which frees it).
#[cfg(not(test))]
static CLIPBOARD: core::sync::atomic::AtomicPtr<core::ffi::c_char> =
    core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// The clipboard's text (NULL without one), the previous ask's freed.
#[cfg(not(test))]
fn clipboard_get(_o: *mut c_void, _a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use ee_base::plat_sdl::exports::PlatClipboardGetText;
    extern "C" {
        fn free(p: *mut c_void);
    }
    // SAFETY: the platform's malloc'ed copy; the previous one is not used again
    unsafe {
        let text = PlatClipboardGetText();
        free(CLIPBOARD.swap(text, core::sync::atomic::Ordering::Relaxed) as *mut c_void);
        text as isize
    }
}

/// `UIObjHost::Media`'s text extent: the text `a`'s width and height in `f[0]`, `f[1]` (LLE/UI round 13: the
/// Rust text's extent, no C++ shim).
#[cfg(not(test))]
fn media_text_extent(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, f: &mut [f32]) -> isize {
    // SAFETY: the host contract (a GEText is its Rust text's pointer)
    let r = unsafe {
        *ee_render::ge::smallobj::ee_ge_text_extent_of(*(a as *const *const ee_render::ge::smallobj::EeGeText))
    };
    f[0] = r.right - r.left;
    f[1] = r.bottom - r.top;
    0
}

/// `RadioOf`: the Rust button of the form's control `a` when it is a radio button, else 0 (the C++'s
/// `GetType() == kControlTypeRadioButton` test: only `UIRadioButton` answers it, and only its record is a radio's).
#[cfg(not(test))]
fn button_radio_of(o: *mut c_void, a: isize, _: isize, _: isize, _: isize, _: &mut [f32]) -> isize {
    let form = crate::direct::with_fields(o, |r| r.mForm).unwrap_or(core::ptr::null_mut());
    let ctl = crate::direct::control(form, a as u32);
    if crate::direct::is_radio(ctl) {
        ctl as isize
    } else {
        0
    }
}

macro_rules! hosts {
    ($( $(#[$m:meta])* $name:ident => [$($t:expr),*]; )*) => {$(
        $(#[$m])*
        #[cfg(not(test))]
        #[allow(clippy::missing_safety_doc)]
        pub unsafe fn $name(
            o: *mut c_void,
            op: EeUiOp,
            a: isize,
            b: isize,
            c: isize,
            d: isize,
            f: *mut f32,
        ) -> isize {
            // SAFETY: the host contract
            unsafe { chain_raw(&[$($t),*], o, op, a, b, c, d, f) }
        }
    )*};
}

hosts! {
    ee_ui_button_host => [base, media, part, button];
    ee_ui_graph_host => [base, media, graph];
    ee_ui_slider_host => [base, media, slider];
    ee_ui_status_bar_host => [base, media];
    ee_ui_label_host => [base, media, part, label];
    ee_ui_scroll_bar_host => [base, part, scroll_bar];
    ee_ui_list_host => [base, part, list];
    ee_ui_bitmap_host => [base, media];
    ee_ui_group_host => [group];
    ee_ui_file_list_host => [file_shared, file_list];
    ee_ui_file_combo_host => [file_shared, file_combo];
    ee_ui_hotkey_host => [hotkey];
    ee_ui_font_table_host => [fonts];
    ee_ui_bg_table_host => [bg_table];
}

/// `UIControl::SetBgOpacity`, `SetBgColor` and `ReleaseCapturedKeyboard` for their C++ callers (only toolkit classes
/// overrode them; LLE/UI round 3): `which` 0 the opacity `f[0]`, 1 the colour `f[0..3]`, 2 the keyboard's release.
/// The override of the control's kind (lle_chains.rs `virt_bg`, `virt_release_keyboard`), else UIControl's.
///
/// # Safety
/// `control` a live control, `f` four floats.
#[cfg(not(test))]
pub unsafe fn ee_ui_control_virt(control: *mut c_void, which: u32, f: *const f32) {
    // SAFETY: the contract
    let v = unsafe { [*f, *f.add(1), *f.add(2), *f.add(3)] };
    match which {
        0 => chains::virt_bg(control, false, v),
        1 => chains::virt_bg(control, true, v),
        _ => chains::virt_release_keyboard(control),
    }
}

/// UIFullBackground's host: the backgrounds' host, its Rust cases (lle_bg_edit.rs: the texture's size and load)
/// before the C++ ones.
///
/// # Safety
/// The host contract: `o` the class's live object, `f` the live floats its op reads and writes.
#[cfg(not(test))]
pub(crate) unsafe fn ee_ui_background_full_host(
    o: *mut c_void,
    op: EeUiOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    f: *mut f32,
) -> isize {
    // SAFETY: the contract
    unsafe { crate::lle_bg_edit::ee_ui_background_host(o, op, a, b, c, d, f) }
}

/// The file lists' `FlDeleteFile`: the file named by the bytes at `a` found on the path `b` and deleted; `f[0]`'s
/// bits whether it was found; the find's (or the delete's) result.
#[cfg(not(test))]
fn file_delete(_o: *mut c_void, a: isize, b: isize, _c: isize, _d: isize, f: &mut [f32]) -> isize {
    let mut file = core::ptr::null_mut();
    // SAFETY: the host contract; file is the find's out
    let mut result = unsafe { crate::lle_cpp::gecalls::fl_find_file(a, b, &mut file) };
    let found = result == 0;
    if found {
        // SAFETY: the file the find made
        unsafe {
            result = ee_base::fs::cppfile::ee_fs_file_delete(file.cast()) as isize;
            crate::lle_cpp::gecalls::file_delete(file as usize);
        }
    }
    f[0] = f32::from_bits(found as u32);
    result
}

/// The events' `InitializeEvent` and `UninitializeEvent`, which no event overrides: kErrorOK.
#[cfg(not(test))]
fn event_virt_ok(_o: *mut c_void, _a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    0
}

/// The hot keys' `HkEntity`: the keyboard's entity of key `a` (`a` itself when there is none, the original's
/// unset local).
#[cfg(not(test))]
fn hotkey_entity(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    let mut e = a as *mut c_void;
    // SAFETY: e is the shim's in-out entity
    unsafe { hotkey_get_entity(a, &mut e) };
    e as isize
}

/// The hot keys' `HkEntityResult`: the keyboard's lookup of key `a`'s entity, its result.
#[cfg(not(test))]
fn hotkey_entity_result(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    let mut e = a as *mut c_void;
    // SAFETY: e is the shim's in-out entity
    unsafe { hotkey_get_entity(a, &mut e) }
}

/// The hot keys' `HkEventCall`: event `a`'s 0 `Uninitialize`, 1 `Dereference`, 2 `Reference`, else `Initialize`.
#[cfg(not(test))]
fn hotkey_event_call(_o: *mut c_void, a: isize, b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::lle_cpp::Cpp;
    let mut cpp = crate::lle_cpp::Ffi;
    let e = a as usize;
    match b {
        0 => cpp.event_uninitialize(e),
        1 => cpp.event_dereference(e),
        2 => cpp.event_reference(e),
        _ => cpp.event_initialize(e),
    }
    0
}

/// The keyboard's entity of a key into `entity` (UIHotKey.cpp), the lookup's result.
///
/// # Safety
/// `entity` a live pointer.
#[cfg(not(test))]
unsafe fn hotkey_get_entity(key: isize, entity: *mut *mut c_void) -> isize {
    // SAFETY: the contract
    unsafe { input::keyboard_entity(key as u32, entity) as isize }
}

/// The GE objects a toolkit object owns by address (`GERhombus`, `GELine`, `GEText`), made and freed here (LLE/UI
/// round 3: their C++ shims were `new` and `delete`): a C++-layout shell of one pointer, the Rust object (the C++
/// classes' only member, `URust`), so the C++ that draws them or calls their members reads them as its classes. Each
/// is freed by the op that pairs with its maker, never by a C++ `delete`.
#[cfg(not(test))]
pub mod ge {
    use core::ffi::c_void;

    use ee_render::ge::game_hosts::{ee_ge_game_prim_new, ee_ge_game_prim_new_line, ee_ge_game_text_new};
    use ee_render::ge::prim::{ee_ge_prim_destroy, EeGePrim, EeGePrimKind};
    use ee_render::ge::smallobj::{ee_ge_text_destroy, EeGeText};

    #[repr(C)]
    struct Shell<T> {
        rust: *mut T,
    }

    /// A new shell whose object `new` makes for the shell's address (the C++ constructor's `this`).
    fn make<T>(new: impl FnOnce(*mut c_void) -> *mut T) -> isize {
        let s = Box::into_raw(Box::new(Shell::<T> { rust: core::ptr::null_mut() }));
        // SAFETY: the new shell
        unsafe { (*s).rust = new(s.cast()) };
        s as isize
    }
    /// The shell `p` freed after `destroy` of its object (nothing for NULL, as `delete`).
    ///
    /// # Safety
    /// `p` is NULL or a shell [`make`] made of `T`, not used again.
    unsafe fn free<T>(p: isize, destroy: unsafe fn(*mut T)) {
        if p != 0 {
            // SAFETY: the contract
            unsafe { destroy(Box::from_raw(p as *mut Shell<T>).rust) }
        }
    }
    /// `new GERhombus`.
    pub fn rhombus_new() -> usize {
        // SAFETY: the game's vertex host; the shell lives until rhombus_delete
        make(|o| unsafe { ee_ge_game_prim_new(o, EeGePrimKind::Rhombus) }) as usize
    }
    /// `new GELine`.
    pub fn line_new() -> usize {
        // SAFETY: as rhombus_new's
        make(|o| unsafe { ee_ge_game_prim_new(o, EeGePrimKind::Line) }) as usize
    }
    /// `new GELine(origin, origin, black, black, 1.0f)`.
    pub(crate) fn line_new_black() -> usize {
        let (origin, black) = ([0.0f32; 2], [0.0f32; 3]);
        // SAFETY: as rhombus_new's; the points and colours live for the call
        make(|o| unsafe {
            ee_ge_game_prim_new_line(
                o,
                origin.as_ptr().cast(),
                origin.as_ptr().cast(),
                black.as_ptr().cast(),
                black.as_ptr().cast(),
                1.0,
            )
        }) as usize
    }
    /// `delete` of a rhombus or line.
    ///
    /// # Safety
    /// As [`free`]'s.
    pub unsafe fn prim_delete(p: usize) {
        // SAFETY: the contract
        unsafe { free::<EeGePrim>(p as isize, ee_ge_prim_destroy) }
    }
    /// `new GEText(font)`.
    ///
    /// # Safety
    /// `font` is a live font (or NULL).
    pub unsafe fn text_new(font: *mut c_void) -> usize {
        // SAFETY: the game's text host; the shell lives until text_free
        make(|o| unsafe { ee_ge_game_text_new(o, font) }) as usize
    }
    /// `delete` of a text.
    ///
    /// # Safety
    /// As [`free`]'s.
    pub unsafe fn text_free(p: usize) {
        // SAFETY: the contract
        unsafe { free::<EeGeText>(p as isize, ee_ge_text_destroy) }
    }
    macro_rules! ops {
        ($( $(#[$m:meta])* $name:ident => |$a:ident| $x:expr; )*) => {$(
            $(#[$m])*
            #[allow(unused_unsafe, unused_variables)]
            pub(crate) fn $name(_o: *mut c_void, $a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
                // SAFETY: the host contract
                unsafe { $x }
            }
        )*};
    }
    ops! {
        /// `new GERhombus`.
        rhombus_create => |a| rhombus_new() as isize;
        /// `delete` of a rhombus `a`.
        rhombus_delete => |a| { prim_delete(a as usize); 0 };
        /// `new GELine(origin, origin, black, black, 1.0f)`.
        line_create => |a| line_new_black() as isize;
        /// `new GELine`.
        line_create_plain => |a| line_new() as isize;
        /// `delete` of a line `a`.
        line_delete => |a| { prim_delete(a as usize); 0 };
        /// `new GEText(font a)`.
        text_create => |a| make(|o| ee_ge_game_text_new(o, a as *mut c_void));
        /// `delete` of a text `a`.
        text_delete => |a| { free::<EeGeText>(a, ee_ge_text_destroy); 0 };
    }
}

/// The GE shells the game's records hold (ee_game: the mini map's lines): [`ge`]'s, none without the C++ game.
pub mod ge_game {
    #[cfg(not(test))]
    pub use super::ge::{line_new, prim_delete};
    /// No line without the C++ game.
    #[cfg(test)]
    pub fn line_new() -> usize {
        0
    }
    /// Nothing to free without the C++ game.
    ///
    /// # Safety
    /// None (the game's contract: `p` a shell [`line_new`] made).
    #[cfg(test)]
    pub fn prim_delete(_p: usize) {}
}

/// The input system's devices and entities (ee_base's: `gISKeyboard`, `gISMouse`, `ISEntity`), which the toolkit's
/// C++ shims called (LLE/UI round 3).
#[cfg(not(test))]
pub(crate) mod input {
    use core::ffi::c_void;

    use ee_base::input::ffi::{self as i, EeInputEntity};
    use ee_base::input::system::{system_keyboard, system_mouse};

    /// `gISKeyboard->GetEntity(key, *out)`.
    ///
    /// # Safety
    /// `out` a live pointer.
    pub(crate) unsafe fn keyboard_entity(key: u32, out: *mut *mut c_void) -> i32 {
        // SAFETY: the contract
        unsafe { i::ee_input_keyboard_entity(system_keyboard(), key, out.cast()) }
    }
    /// `gISMouse->GetEntity(button, *out)`.
    ///
    /// # Safety
    /// `out` a live pointer.
    pub(crate) unsafe fn mouse_entity(button: u32, out: *mut *mut c_void) -> i32 {
        // SAFETY: the contract
        unsafe { i::ee_input_mouse_entity(system_mouse(), button, out.cast()) }
    }
    fn e(a: isize) -> *const EeInputEntity {
        a as *const EeInputEntity
    }
    macro_rules! ops {
        ($( $(#[$m:meta])* $name:ident => |$a:ident| $x:expr; )*) => {$(
            $(#[$m])*
            #[allow(unused_unsafe, unused_variables)]
            pub(crate) fn $name(_o: *mut c_void, $a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
                // SAFETY: the host contract
                unsafe { $x }
            }
        )*};
    }
    ops! {
        /// `a->GetValue()`.
        entity_value => |a| i::ee_input_entity_value(e(a)) as isize;
        /// `a->JustDoublePressed()`.
        entity_double_pressed => |a| i::ee_input_entity_just_double_pressed(e(a)) as isize;
        /// `a->JustPressed()`.
        entity_just_pressed => |a| i::ee_input_entity_just_pressed(e(a)) as isize;
        /// `a->JustUnpressed()`.
        entity_just_unpressed => |a| i::ee_input_entity_just_unpressed(e(a)) as isize;
        /// `a->GetIndex()`.
        entity_index => |a| i::ee_input_entity_index(e(a)) as isize;
        /// `gISKeyboard->GetModifierState()`.
        keyboard_modifiers => |a| i::ee_input_keyboard_modifiers(system_keyboard()) as isize;
        /// `ISKeyboard::ComputeModifierState(a)`.
        modifier_of => |a| i::ee_input_modifier_state(a as u32) as isize;
        /// `gISKeyboard->GetShouldUpdate()`.
        keyboard_should_update => |a| i::ee_input_keyboard_should_update(system_keyboard()) as isize;
        /// `gISMouse->GetShouldUpdate()`.
        mouse_should_update => |a| i::ee_input_mouse_should_update(system_mouse()) as isize;
    }
}

/// The font table's `TblFileReadCount`: the file `a`'s next count, packed with the read's result (count << 32).
#[cfg(not(test))]
fn font_file_read_count(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::lle_cpp::{Cpp, EeUiShimULongOut};
    let mut count: u32 = 0;
    let result = crate::lle_cpp::Ffi.file_read_count(a as usize, EeUiShimULongOut::of(&mut count));
    ((count as u64) << 32 | result as u32 as u64) as isize
}

/// The font table's `TblFileRead`: `c` bytes of the file `a` into `b`.
#[cfg(not(test))]
fn font_file_read(_o: *mut c_void, a: isize, b: isize, c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::lle_cpp::{Cpp, EeUiShimU8Out};
    crate::lle_cpp::Ffi.file_read(a as usize, EeUiShimU8Out(b as *mut u8), c as u32) as isize
}

/// The background table's `BgtFileCount`: the file's (the object's) next count in `f[0]`'s bits, the read's result.
#[cfg(not(test))]
fn bg_table_file_count(o: *mut c_void, _a: isize, _b: isize, _c: isize, _d: isize, f: &mut [f32]) -> isize {
    use crate::lle_cpp::{Cpp, EeUiShimULongOut};
    let mut count: u32 = 0;
    let result = crate::lle_cpp::Ffi.file_read_count(o as usize, EeUiShimULongOut::of(&mut count));
    f[0] = f32::from_bits(count);
    result as isize
}

// ---- the controls table's constructors, setters and texts (UI round 16: UIControlsTableHost's switches)

/// A table setter: a Rust op of [`chains`] (LLE/UI round 2 pass 2; the C++ shims Rust since LLE/UI round 11).
#[cfg(not(test))]
#[derive(Clone, Copy)]
enum SetFn {
    R(fn(*mut c_void, isize, isize, isize, isize, &mut [f32]) -> isize),
}

/// `TblSet`'s setters by [`Set`] (`None`: Rust's, [`table_set`] and [`table_call`]).
#[cfg(not(test))]
const SET: [Option<SetFn>; 45] = [
    Some(SetFn::R(chains::tbl_set_button_text)),
    Some(SetFn::R(chains::tbl_set_button_focused_color)),
    Some(SetFn::R(chains::tbl_set_button_down_sound)),
    Some(SetFn::R(chains::tbl_set_button_up_sound)),
    None,
    Some(SetFn::R(chains::tbl_set_check_set_checked)),
    Some(SetFn::R(chains::tbl_set_combo_focused_rect)),
    Some(SetFn::R(chains::tbl_set_combo_selected_bg)),
    Some(SetFn::R(chains::tbl_set_combo_selection)),
    Some(SetFn::R(chains::tbl_set_combo_text_box_opacity)),
    Some(SetFn::R(chains::tbl_set_combo_text_box_color)),
    Some(SetFn::R(chains::tbl_set_combo_list_always_dirty)),
    Some(SetFn::R(chains::tbl_set_edit_number)),
    Some(SetFn::R(chains::tbl_set_edit_text)),
    Some(SetFn::R(chains::tbl_set_edit_selected_bg)),
    Some(SetFn::R(chains::tbl_set_list_focused_rect)),
    Some(SetFn::R(chains::tbl_set_list_selected_bg)),
    Some(SetFn::R(chains::tbl_set_list_scroll_opacity)),
    Some(SetFn::R(chains::tbl_set_list_selection)),
    None,
    Some(SetFn::R(chains::tbl_set_graph_font)),
    Some(SetFn::R(chains::tbl_set_graph_font_color)),
    Some(SetFn::R(chains::tbl_set_radio_up_unchecked)),
    None,
    Some(SetFn::R(chains::tbl_set_scroll_range)),
    Some(SetFn::R(chains::tbl_set_scroll_value)),
    Some(SetFn::R(chains::tbl_set_slider_range)),
    Some(SetFn::R(chains::tbl_set_slider_value)),
    Some(SetFn::R(chains::tbl_set_slider_page)),
    Some(SetFn::R(chains::tbl_set_status_range)),
    Some(SetFn::R(chains::tbl_set_status_value)),
    Some(SetFn::R(chains::tbl_set_status_color)),
    Some(SetFn::R(chains::tbl_set_status_opacity)),
    Some(SetFn::R(chains::tbl_set_status_text)),
    Some(SetFn::R(chains::tbl_set_status_focused_color)),
    Some(SetFn::R(chains::tbl_set_label_number)),
    Some(SetFn::R(chains::tbl_set_label_align)),
    Some(SetFn::R(chains::tbl_set_label_scroll_opacity)),
    Some(SetFn::R(chains::tbl_set_label_fit)),
    Some(SetFn::R(chains::part_set_bg_color)),
    Some(SetFn::R(chains::part_set_bg_opacity)),
    Some(SetFn::R(chains::tbl_set_always_dirty)),
    Some(SetFn::R(chains::tbl_set_set_rectangle)),
    Some(SetFn::R(chains::table_change_font)),
    Some(SetFn::R(chains::tbl_set_set_trigger)),
];

/// A chain op: the object, four numbers, the float buffer.
#[cfg(not(test))]
type ChainOp = fn(*mut c_void, isize, isize, isize, isize, &mut [f32]) -> isize;

/// `SetupText`'s texts by class (tableobj.rs `TEXT_*`).
#[cfg(not(test))]
const TEXT: [ChainOp; 8] = [
    chains::tbl_text_button,
    chains::tbl_text_check,
    chains::tbl_text_combo,
    chains::tbl_text_edit,
    chains::tbl_text_list,
    chains::tbl_text_check,
    chains::tbl_text_label,
    chains::tbl_text_status,
];

/// `TblMake`: the constructor of the record at `a`'s kind -> the control.
#[cfg(not(test))]
pub(crate) fn table_make(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    use crate::buttonobj::EeUiButtonCall as B;
    use crate::tableobj::EeUiTableKind as K;
    // SAFETY: the host contract
    let m = unsafe { &*(a as *const crate::tableobj::EeUiTableMake) };
    // SAFETY: the host contract; Rust-allocated toolkit control
    let control = unsafe { crate::lle_make::make_control(m) } as isize;
    let button = |call: B, i: isize, r: &crate::rect::UiRect| {
        let mut buf = [r.bottom, r.left, r.right, r.top];
        if let Some(o) = crate::direct::get_ref::<crate::buttonobj::EeUiButton>(
            crate::direct::Kind::Button,
            control as *const c_void,
        ) {
            // SAFETY: a live button; buf four floats
            unsafe { crate::buttonobj::ee_ui_button_call(&o, call, i, 0, buf.as_mut_ptr()) };
        }
    };
    if m.kind == K::ScalableButton {
        for (i, r) in [m.normal_rect, m.focused_rect, m.pressed_rect].iter().enumerate() {
            button(B::ScalableInit, i as isize, r);
        }
        button(B::SetTextRectangle, 0, &m.rect);
    } else if m.kind == K::DualButton {
        button(B::DualInit, 0, &m.rect);
    }
    control
}

/// `TblSet`: control `a`'s setter `b` with `c`, `d` and `f`; `SetupText` sets up the text of class `c` (tableobj.rs
/// `TEXT_*`) through [`ee_ui_table_setup_text`].
#[cfg(not(test))]
fn table_set(o: *mut c_void, a: isize, b: isize, c: isize, d: isize, f: &mut [f32]) -> isize {
    use crate::tableobj::EeUiTableSet as Set;
    if b == Set::SetupText as isize {
        let text = TEXT[c as usize](o, a, b, c, d, f);
        // SAFETY: the table and the control's text
        unsafe { ee_ui_table_setup_text(o, text as *mut c_void) };
    } else if let Some(Some(SetFn::R(s))) = SET.get(b as usize) {
        s(o, a, b, c, d, f);
    }
    0
}

/// `UIControlsTable::SetupGEText(text)`: the text transparent, in the description's text colour.
///
/// # Safety
/// `table` is a live C++ `UIControlsTable`, `text` a live `GEText`.
#[cfg(not(test))]
pub unsafe fn ee_ui_table_setup_text(table: *mut c_void, text: *mut c_void) {
    let mut f = [0.0f32; 4];
    own::text_set_transparent(table, text as isize, 1, 0, 0, &mut f);
    chains::tbl_text_fg(table, text as isize, 0, 0, 0, &mut f);
}

// ---- the ops whose C++ shim was one call on a Rust object of another crate (LLE/UI round 2): Rust's own calls

/// The toolkit's polls (`TMPoll`, whose only member is ee_base's [`EeTimePoll`]): the objects' timers (the buttons',
/// edit boxes', forms', labels' and lists' `PollCreate` .. `PollSetDelay`; `a` the poll, `b` a new delay) are Rust
/// records made and freed here, never seen by the C++.
#[cfg(not(test))]
mod polls {
    use core::ffi::c_void;
    use ee_base::time::{self as t, EeTimePoll};
    use std::sync::Mutex;

    static POLLS: Mutex<Vec<Option<EeTimePoll>>> = Mutex::new(Vec::new());

    fn with_poll<R: Default>(a: isize, f: impl FnOnce(&mut EeTimePoll) -> R) -> R {
        let id = a as usize;
        if id == 0 {
            return R::default();
        }
        let mut g = POLLS.lock().unwrap_or_else(|e| e.into_inner());
        g.get_mut(id - 1).and_then(Option::as_mut).map_or_else(R::default, f)
    }

    /// `new TMPoll(a, 0, false)`: a stopped millisecond poll of delay `a`.
    pub(super) fn create(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
        let mut poll = EeTimePoll::default();
        // SAFETY: a fresh record
        unsafe { t::ee_time_poll_init(&mut poll, a as u32, 0, false) };
        let mut g = POLLS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((idx, slot)) = g.iter_mut().enumerate().find(|(_, s)| s.is_none()) {
            *slot = Some(poll);
            (idx + 1) as isize
        } else {
            g.push(Some(poll));
            g.len() as isize
        }
    }

    pub(super) fn delete(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
        let id = a as usize;
        if id != 0 {
            let mut g = POLLS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(slot) = g.get_mut(id - 1) {
                *slot = None;
            }
        }
        0
    }
    macro_rules! poll_ops {
        ($( $name:ident => |$q:ident, $b:ident| $e:expr; )*) => {$(
            pub(super) fn $name(_o: *mut c_void, a: isize, $b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
                with_poll(a, |$q| {
                    // SAFETY: a live record in POLLS
                    unsafe { $e }
                })
            }
        )*};
    }
    poll_ops! {
        running => |q, _b| t::ee_time_poll_is_running(q) as isize;
        poll => |q, _b| t::ee_time_poll_poll(q) as isize;
        start => |q, _b| { t::ee_time_poll_start(q); 0 };
        stop => |q, _b| { t::ee_time_poll_stop(q); 0 };
        pause => |q, _b| { t::ee_time_poll_pause(q); 0 };
        resume => |q, _b| { t::ee_time_poll_resume(q); 0 };
        time_left => |q, _b| t::ee_time_poll_time_left(q) as isize;
        set_delay => |q, b| { t::ee_time_poll_set_time_delay(q, b as u32); 0 };
    }

    /// The hot keys' pressed poll (the original's `UIHotKey::sPressedPoll`: 50 ms, running from the first update),
    /// polled once per manager update (`MgrHotKeyPoll`).
    pub(super) fn hot_key(_o: *mut c_void, _a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
        static POLL: std::sync::Mutex<Option<EeTimePoll>> = std::sync::Mutex::new(None);
        let mut g = POLL.lock().unwrap_or_else(|e| e.into_inner());
        let q = g.get_or_insert_with(|| {
            let mut q = EeTimePoll::default();
            // SAFETY: a live record
            unsafe { t::ee_time_poll_init(&mut q, 50, 0, true) };
            q
        });
        // SAFETY: a live record
        unsafe { t::ee_time_poll_poll(q) };
        0
    }
}

/// The ops on the locks, the clock, the shared keys, the clipboard and the texts (LLE/UI round 2): each shim was one
/// call on a Rust object of ee_base or ee_render (a `TSCriticalSection*` is ee_base's section, a `GEText`'s only
/// member ee_render's text, the keys [`crate::lle_control`]'s slots of ee_base's input entities).
#[cfg(not(test))]
mod own {
    use core::ffi::c_void;

    use ee_base::input::ffi as input;
    use ee_base::math::types::Ge2DPoint;
    use ee_base::ts::{self, EeTsSection};
    use ee_render::ge::smallobj::{self as ge, EeGeText};

    use crate::lle_control::{key, EeUiKey};

    macro_rules! ops {
        ($( $(#[$m:meta])* $name:ident => |$a:ident, $b:ident, $f:ident| $e:expr; )*) => {$(
            $(#[$m])*
            #[allow(unused_variables, unused_unsafe)]
            pub(super) fn $name(_o: *mut c_void, $a: isize, $b: isize, _c: isize, _d: isize, $f: &mut [f32]) -> isize {
                // SAFETY: the host contract
                unsafe { $e }
            }
        )*};
    }

    fn section(a: isize) -> *mut EeTsSection {
        a as *mut EeTsSection
    }
    /// A C++ `GEText*`'s text.
    ///
    /// # Safety
    /// `a` is a live `GEText`.
    unsafe fn text(a: isize) -> *mut EeGeText {
        // SAFETY: the contract (the class's one member)
        unsafe { *(a as *const *mut EeGeText) }
    }
    /// `((GEFont*)font)->GetHeight()`.
    ///
    /// # Safety
    /// `font` is a live `GEFont`.
    unsafe fn height(font: usize) -> isize {
        // SAFETY: the contract
        unsafe { ge::ee_ge_font_value(ee_render::ge::cppobj::counted(font), ge::EeGeFontValue::Height) as isize }
    }
    /// # Safety
    /// `f` holds three floats; `t` a live text.
    unsafe fn set_color(t: isize, foreground: bool, f: &[f32]) -> isize {
        // SAFETY: the contract
        unsafe { core::ptr::copy(f.as_ptr(), ge::ee_ge_text_color(text(t), foreground), 3) };
        0
    }

    ops! {
        /// `TSScheduler::DestroyCriticalSection(a)` (the form's and the manager's locks).
        lock_delete => |a, b, f| { ts::ee_ts_section_free(section(a)); 0 };
        /// `a->Enter()`.
        lock_enter => |a, b, f| { ts::ee_ts_section_enter(section(a)); 0 };
        /// `a->Leave()`.
        lock_leave => |a, b, f| { ts::ee_ts_section_leave(section(a)); 0 };
        /// `TMGetTime()`.
        now => |a, b, f| ee_base::time::ee_time_get() as isize;
        /// The form's keys looked up (`UIControl::Key(Tab) != NULL`).
        keys_ready => |a, b, f| (key(EeUiKey::Tab) != 0) as isize;
        /// Tab just pressed.
        tab_just_pressed => |a, b, f| input::ee_input_entity_just_pressed(key(EeUiKey::Tab) as *const _) as isize;
        /// Shift's value.
        shift_value => |a, b, f| input::ee_input_entity_value(key(EeUiKey::Shift) as *const _) as isize;
        /// The wheel looked up (`UIManager::GetMouseWheel() != NULL`).
        mouse_wheel => |a, b, f| (key(EeUiKey::MouseWheel) != 0) as isize;
        /// The wheel's scroll step: -1 rolled forward, 1 back, 0 still.
        wheel_amount => |a, b, f| crate::managerobj::ee_ui_manager_wheel_scroll_amount(
            input::ee_input_entity_normalized_value(key(EeUiKey::MouseWheel) as *const _)) as isize;
        /// The platform's clipboard set to the text `a` (the edit box's copy and cut).
        clipboard_set => |a, b, f| {
            let text = core::ffi::CStr::from_ptr(a as *const core::ffi::c_char).to_bytes();
            ee_base::plat_sdl::exports::set_clipboard_text(&String::from_utf8_lossy(text));
            0
        };
        /// `a->SetFont(b)`.
        text_set_font => |a, b, f| { ge::ee_ge_text_set_font(text(a), b as *mut c_void); 0 };
        /// `*a = *b`.
        text_copy => |a, b, f| { ge::ee_ge_text_assign(text(a), text(b)); 0 };
        /// `a->SetLocation(GE2DPoint(f[0], f[1]))`.
        text_set_location => |a, b, f| { *ge::ee_ge_text_location(text(a)) = Ge2DPoint { x: f[0], y: f[1] }; 0 };
        /// `a->SetFgColor(GEColor(f[0], f[1], f[2]))`.
        text_set_fg_color => |a, b, f| set_color(a, true, f);
        /// `a->SetBgColor(GEColor(f[0], f[1], f[2]))`.
        text_set_bg_color => |a, b, f| set_color(a, false, f);
        /// `a->SetIsTransparent(b != 0)`.
        text_set_transparent => |a, b, f| { ge::ee_ge_text_set_transparent(text(a), b != 0); 0 };
        /// `a->GetText().GetLength()` (LLE/UI round 13: the shims below were C++ one-statement cases).
        text_length => |a, b, f| ee_base::ustring::ee_uwstring_length(ee_render::ge::cppobj::wstr(ge::ee_ge_text_string(text(a)) as usize)) as isize;
        /// `a->SetText(*(const UWideString*)b)`.
        text_set_text => |a, b, f| { ge::ee_ge_text_set_text(text(a), b as *const c_void); 0 };
        /// `a->SetText(UWideString((const char*)b))` (the edit box's and the graph's).
        text_set_bytes => |a, b, f| {
            let w = ee_base::ustring::ee_uwstring_new_text(b as *const core::ffi::c_char);
            ge::ee_ge_text_set_text(text(a), &w as *const _ as *const c_void);
            ee_base::ustring::ee_uwstring_delete(w);
            0
        };
        /// `a->GetFont()->GetHeight()`.
        text_font_height => |a, b, f| height(ge::ee_ge_text_font(text(a)) as usize);
        /// `((GEFont*)a)->GetHeight()`.
        font_height => |a, b, f| height(a as usize);
        /// `((GEFont*)a)`'s bitmap font is not NULL.
        font_has_bitmap => |a, b, f| !ge::ee_ge_font_bitmap(ee_render::ge::cppobj::counted(a as usize)).is_null() as isize;
        /// `GEBitmap::Make()`.
        bitmap_new => |a, b, f| ee_render::ge::cppobj::made::ee_ge_bitmap_make() as isize;
        /// The controls table's string's `GetLength()` (a `UWideString*`).
        tbl_string_length => |a, b, f| ee_base::ustring::ee_uwstring_length(ee_render::ge::cppobj::wstr(a as usize)) as isize;
        /// `delete (UWideString*)a` (the controls table's string: lle_cpp.rs `string_new`).
        tbl_string_delete => |a, b, f| { ee_render::ge::cppobj::owned::wstr_delete(a as usize); 0 };
    }
}

/// The ops that read or write a control's own members (LLE/UI round 2): the members are the record
/// [`EeUiControlFields`](crate::controlobj::EeUiControlFields) (`UIControl`'s base), which [`crate::direct`] finds by
/// the C++ control, so Rust reads them in place (as the one-statement shims did through the C++ object).
#[cfg(not(test))]
mod fields {
    use core::ffi::c_void;

    use crate::controlobj::EeUiControlFields;
    use crate::direct;

    /// The record of the control `o`, NULL when it has none.
    fn rec(o: *const c_void) -> *mut EeUiControlFields {
        direct::fields(o as *mut c_void)
    }

    /// `get` of the control `o`'s record (0 when it has none).
    pub(super) fn get(o: *const c_void, get: impl FnOnce(&EeUiControlFields) -> isize) -> isize {
        // SAFETY: a live record (the registry forgets it in the destructor)
        unsafe { rec(o).as_ref() }.map_or(0, get)
    }

    /// `set` on the control `o`'s record.
    pub(super) fn set(o: *const c_void, set: impl FnOnce(&mut EeUiControlFields)) {
        // SAFETY: as get
        if let Some(r) = unsafe { rec(o).as_mut() } {
            set(r)
        }
    }

    macro_rules! ops {
        ($( $(#[$m:meta])* $name:ident => |$o:ident, $a:ident, $f:ident| $e:expr; )*) => {$(
            $(#[$m])*
            #[allow(unused_variables, unused_unsafe)]
            pub(super) fn $name($o: *mut c_void, $a: isize, _b: isize, _c: isize, _d: isize, $f: &mut [f32]) -> isize {
                // SAFETY: the host contract
                unsafe { $e }
            }
        )*};
    }

    ops! {
        border_thickness => |o, a, f| get(o, |r| r.mBorderThickness as isize);
        index => |o, a, f| get(o, |r| r.mIndex as isize);
        border_type => |o, a, f| get(o, |r| r.mBorderType as isize);
        set_border_type => |o, a, f| { set(o, |r| r.mBorderType = a as u32); 0 };
        always_dirty => |o, a, f| get(o, |r| r.mAlwaysDirty as isize);
        set_always_dirty => |o, a, f| { set(o, |r| r.mAlwaysDirty = a != 0); 0 };
        /// `f[0] = GetBorderOpacity()`.
        border_opacity => |o, a, f| { f[0] = f32::from_bits(get(o, |r| r.mBorderOpacity.to_bits() as isize) as u32); 0 };
        /// `SetBorderOpacity(f[0])`.
        set_border_opacity => |o, a, f| { let v = f[0]; set(o, |r| r.mBorderOpacity = v); 0 };
        /// `f[0]` = the background rhombus's first opacity (LLE/UI round 13: was a C++ shim).
        bg_rhombus_opacity => |o, a, f| {
            let rhombus = get(o, |r| r.mBgRhombus as isize) as usize;
            let prim = ee_render::ge::cppobj::plain::<ee_render::ge::prim::EeGePrim>(rhombus);
            let p = f.as_mut_ptr();
            ee_render::ge::prim::ee_ge_prim_opacities(prim, p, p, p, p);
            0
        };
        /// The form's control in slot `a`: its left button down (`GetForm()->GetControl(a)->mLeftButtonDown`).
        slot_left_down => |o, a, f| slot(o, a, |r| r.mLeftButtonDown as isize);
        /// The same, its right button.
        slot_right_down => |o, a, f| slot(o, a, |r| r.mRightButtonDown as isize);
    }

    /// `get` of the record of the control in the slot `a` of `o`'s form.
    fn slot(o: *const c_void, a: isize, g: impl FnOnce(&EeUiControlFields) -> isize) -> isize {
        let form = get(o, |r| r.mForm as isize) as *mut c_void;
        get(direct::control(form, a as u32), g)
    }

    /// The control's left button down (`mLeftButtonDown`: the mouse dispatch's).
    pub(crate) fn left_down(control: usize) -> bool {
        get(control as *const c_void, |r| r.mLeftButtonDown as isize) != 0
    }
    pub(crate) fn right_down(control: usize) -> bool {
        get(control as *const c_void, |r| r.mRightButtonDown as isize) != 0
    }
    pub(crate) fn set_left_down(control: usize, down: bool) {
        set(control as *const c_void, |r| r.mLeftButtonDown = down)
    }
    pub(crate) fn set_right_down(control: usize, down: bool) {
        set(control as *const c_void, |r| r.mRightButtonDown = down)
    }
}
#[cfg(not(test))]
pub(crate) use fields::{
    left_down as control_left_down, right_down as control_right_down, set_left_down as control_set_left_down,
    set_right_down as control_set_right_down,
};

/// The toolkit's own controls made of a control's parts (LLE/UI round 5): the combo box's drop button, text box and
/// list, the scroll bars of an edit box, a list and a label, the scroll bar's slider and arrows, the button's label.
/// Each was a C++ `new` of a toolkit class with its owner's id, form and index; each is now the controls table's
/// maker of the class ([`crate::direct::make`]) over the same arguments.
#[cfg(not(test))]
pub(crate) mod makers {
    use core::ffi::c_void;

    use crate::direct::{self, Cpp};
    use crate::rect::UiRect;
    use crate::tableobj::{EeUiTableKind as K, EeUiTableMake as Make};

    /// The arguments for a part of `owner` (its id, form and index; `border`), of `kind` in `rect`.
    fn part(owner: *mut c_void, kind: K, rect: UiRect, border: u32) -> Make {
        let (id, form, index) =
            direct::with_fields(owner, |r| (r.mId, r.mForm, r.mIndex)).unwrap_or((0, core::ptr::null_mut(), 0));
        Make::of(kind, id, form, index, border, rect)
    }

    /// `owner`'s border thickness.
    fn border(owner: *mut c_void) -> u32 {
        direct::with_fields(owner, |r| r.mBorderThickness).unwrap_or(0)
    }

    /// `delete control` (a `UIControl*`).
    pub(crate) fn control_delete(control: *mut c_void) {
        let null = core::ptr::null_mut();
        crate::lle_make::delete_part(null, control as isize, 0, 0, 0, &mut []);
    }

    /// `delete key` (a `UIHotKey*`).
    pub(crate) fn hot_key_delete(key: *mut c_void) {
        crate::lle_make::hot_key_delete(key)
    }

    /// `new UIHotKey` (a form's hot key, made empty).
    pub(crate) fn hot_key_new() -> *mut c_void {
        crate::lle_make::hot_key_new()
    }

    /// `new UIScrollBar(owner's id, GE2DPoint(x, y), length, 1, owner's form, index, border)`.
    fn scroll_bar(owner: *mut c_void, x: f32, y: f32, length: f32) -> Cpp {
        let mut m = part(owner, K::ScrollBar, UiRect::new(x, y, 0.0, 0.0), border(owner));
        m.length = length;
        m.style = 1;
        direct::make(&m)
    }

    /// `UIObjHost::Rect(f)`: the floats bottom, left, right, top.
    fn host_rect(f: &[f32]) -> UiRect {
        UiRect::new(f[1], f[3], f[2], f[0])
    }

    /// `new UIButton(combo's id, normal, NULL, pressed, rect, form, index, 0)`: the combo box's drop button.
    pub(crate) fn combo_new_drop(combo: usize, normal: usize, pressed: usize, l: f32, t: f32, r: f32, b: f32) -> usize {
        let mut m = part(combo as *mut c_void, K::Button, UiRect::new(l, t, r, b), 0);
        (m.normal, m.pressed) = (normal as isize, pressed as isize);
        direct::make(&m) as usize
    }

    /// `new UITextLabel(UWideString(""), font, combo's id, rect, form, 0, index, border)`: the combo box's text.
    pub(crate) fn combo_new_label(combo: usize, font: usize, l: f32, t: f32, r: f32, b: f32, border: u32) -> usize {
        let mut m = part(combo as *mut c_void, K::TextLabel, UiRect::new(l, t, r, b), border);
        m.font = font as isize;
        m.chars = c"".as_ptr();
        direct::make(&m) as usize
    }

    /// `new UIEditBox(combo's id, font, max_chars, false, rect, form, index, border, false, false)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn combo_new_edit(
        combo: usize,
        font: usize,
        max_chars: u32,
        l: f32,
        t: f32,
        r: f32,
        b: f32,
        border: u32,
    ) -> usize {
        let mut m = part(combo as *mut c_void, K::EditBox, UiRect::new(l, t, r, b), border);
        m.font = font as isize;
        m.max_chars = max_chars as i32;
        direct::make(&m) as usize
    }

    /// `new UILBString(combo's id, *data, font, true, rect, form, index, border)`: the drop-down list.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn combo_new_list(
        combo: usize,
        data: usize,
        font: usize,
        l: f32,
        t: f32,
        r: f32,
        b: f32,
        border: u32,
    ) -> usize {
        let mut m = part(combo as *mut c_void, K::ListBox, UiRect::new(l, t, r, b), border);
        (m.strings, m.font, m.flag_a) = (data as isize, font as isize, true);
        direct::make(&m) as usize
    }

    /// The edit box's scroll bar at (x, y).
    pub(crate) fn edit_scroll_bar_new(edit: usize, x: f32, y: f32, length: f32) -> usize {
        scroll_bar(edit as *mut c_void, x, y, length) as usize
    }

    /// `CreateScrollBar` of a list box or a label (`o`): at (f[0], f[1]), f[2] long.
    pub(crate) fn create_scroll_bar(o: *mut c_void, _: isize, _: isize, _: isize, _: isize, f: &mut [f32]) -> isize {
        scroll_bar(o, f[0], f[1], f[2]) as isize
    }

    /// The button `o`'s label: `new UITextLabel(*text a, font b, id, UIObjHost::Rect(f), form, 0, index, 0)`.
    pub(crate) fn button_label_create(o: *mut c_void, a: isize, b: isize, _: isize, _: isize, f: &mut [f32]) -> isize {
        let mut m = part(o, K::TextLabel, host_rect(f), 0);
        (m.text, m.font) = (a, b);
        direct::make(&m) as isize
    }

    /// The scroll bar `o`'s slider: `new UISlider(id, UIObjHost::Rect(f), style a, form, index, border b)`.
    pub(crate) fn bar_create_slider(o: *mut c_void, a: isize, b: isize, _: isize, _: isize, f: &mut [f32]) -> isize {
        let mut m = part(o, K::Slider, host_rect(f), b as u32);
        m.style = a as i32;
        direct::make(&m) as isize
    }

    /// The scroll bar `o`'s 19 x 19 arrow at (f[0], f[1]): `new UIButton(id, a, NULL, b, rect, form, index, 0)`.
    pub(crate) fn bar_create_button(o: *mut c_void, a: isize, b: isize, _: isize, _: isize, f: &mut [f32]) -> isize {
        let (x, y) = (f[0], f[1]);
        let mut m = part(o, K::Button, UiRect::new(x, y, x + 19.0, y + 19.0), 0);
        (m.normal, m.pressed) = (a, b);
        direct::make(&m) as isize
    }
}
