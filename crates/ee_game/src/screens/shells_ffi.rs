//! `extern "C"` for the generic C++ shells' kinds (`shells.rs`): made, asked and freed by the shells
//! (`ee/EEUIShell.h`); the host is `ee_screenscpp_shell` (`User Interface Thread/EEUIShell.cpp`). The shells by
//! control ([`with`]) for the Rust that holds a shell's control.

use core::ffi::{c_char, c_void};
use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::screens::shells::{make_kind, Cpp, Ctx, EeScreensShell, ShellHost, EE_SCREENS_SH_ID};

struct CppHost;

impl ShellHost for CppHost {
    fn call(&self, ctl: Cpp, op: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        use crate::screens::shells_editor::{EE_SCREENS_SH_MAP_KIND, EE_SCREENS_SH_TERRAIN_CHECK};
        let form = || ee_ui::direct::with_fields(ctl, |r| r.mForm).unwrap_or(core::ptr::null_mut());
        match op {
            // the Rust that answers (no C++ hop)
            // (`c_ulong` is `u32` on Windows, `u64` on LP64)
            #[allow(clippy::unnecessary_cast)]
            EE_SCREENS_SH_ID => ee_ui::direct::with_fields(ctl, |r| i64::from(r.mId as u32)).unwrap_or(0),
            // the tech lists' epoch of an id and gTechTree.Get(a)->mData->mID (the trees are Rust's)
            #[allow(clippy::unnecessary_cast)]
            crate::screens::shells_tech::EE_SCREENS_SH_TECH_EPOCH => {
                i64::from(ee_sim::tech::tech_ids::epoch_of(a as i32 as i32))
            }
            crate::screens::shells_tech::EE_SCREENS_SH_TECH_DATA_ID => {
                use crate::tech_tree::objects::{get, global_tree, node_data};
                // SAFETY: the database tree's live node and its data
                unsafe { (*node_data(get(global_tree(), a as i32))).mID as i64 }
            }
            // SAFETY: the shell's form
            EE_SCREENS_SH_MAP_KIND => {
                crate::screens::editor_map_ffi::ee_screens_semp_kind(form(), a as u32);
                0
            }
            // SAFETY: the shell's form
            EE_SCREENS_SH_TERRAIN_CHECK => {
                crate::screens::editor_terrain_ffi::ee_screens_setn_check(form(), a as u32);
                0
            }
            // a string list shell's members (the Rust list's: UIListBox's)
            op @ (crate::screens::shells::EE_SCREENS_SH_SCROLL_CAPTURED
            | crate::screens::shells_tech::EE_SCREENS_SH_LIST_VIEW
            | crate::screens::shells_tech::EE_SCREENS_SH_LIST_DELETE_ALL
            | crate::screens::shells_tech::EE_SCREENS_SH_LIST_APPEND_BYTES
            | crate::screens::shells_tech::EE_SCREENS_SH_LIST_LINE_COUNT
            | crate::screens::shells_tech::EE_SCREENS_SH_LIST_START_LINE
            | crate::screens::shells_tech::EE_SCREENS_SH_LIST_SELECT_SCROLL) => list_member(ctl, op, a as isize),
            // a string list's selected background (a rhombus: its Rust object): its colour f[0..3] or opacity f[0]
            op @ (crate::screens::shells::EE_SCREENS_SH_SELECTED_COLOR
            | crate::screens::shells::EE_SCREENS_SH_SELECTED_OPACITY) => {
                selected_background(ctl, op == crate::screens::shells::EE_SCREENS_SH_SELECTED_COLOR, f);
                0
            }
            // the form's control of an id (and a string list's line count by its id)
            crate::screens::shells_tech::EE_SCREENS_SH_FORM_CONTROL => form_control(ctl, a) as i64,
            crate::screens::shells_editor::EE_SCREENS_SH_LIST_COUNT => {
                ee_ui::direct::list_op(form_control(ctl, a), ee_ui::obj::EeUiOp::ListLineCount, 0, 0, 0)
                    .map_or(0, |r| r.0 as i64)
            }
            crate::screens::shells_tech::EE_SCREENS_SH_KIND_OP => {
                op_of(a as Cpp, (b >> 32) as u32, b & 0xffff_ffff, 0).unwrap_or(0)
            }
            // SAFETY: the shell's live control; the host's float buffer is four floats
            // the cases that are Rust's over the C++ shims (shell_calls.rs), else the C++ host
            _ => crate::screens::shell_calls::call(&mut crate::screens::game_cpp::Ffi, ctl as usize, op, a, b, f)
                .unwrap_or_else(|| cpp_shell(ctl, op, a, b, f)),
        }
    }
}

/// `((UILBString*)ctl)->GetSelectedBackground()->SetColor(GEColor(f))` (`color`) or `->SetOpacity(f[0])`.
fn selected_background(ctl: Cpp, color: bool, f: &[f32; 4]) {
    use ee_render::ge::prim::{ee_ge_prim_set_opacities, ee_ge_prim_vertices4, EeGePrim};
    let rhombus = ee_ui::direct::list_call(ctl, ee_ui::listobj::EeUiListCall::SelectedBackground, 0, 0).unwrap_or(0);
    if rhombus == 0 {
        return;
    }
    // SAFETY: a live GERhombus (its one member, its Rust object)
    let p = unsafe { *(rhombus as *const *mut EeGePrim) };
    let rgb = [f[0], f[1], f[2]];
    let c = rgb.as_ptr().cast::<c_void>();
    // SAFETY: the live rhombus; the colour three floats (GEColor)
    unsafe {
        if color {
            ee_ge_prim_vertices4(p, ee_render::ge::bmpobj::EeGeBmpOp::VertexSetColor, c, c, c, c);
        } else {
            ee_ge_prim_set_opacities(p, 4, f[0], f[0], f[0], f[0]);
        }
    }
}

/// `ctl->GetForm()->GetControlById(id)`.
fn form_control(ctl: Cpp, id: i64) -> Cpp {
    let form = ee_ui::direct::with_fields(ctl, |r| r.mForm).unwrap_or(core::ptr::null_mut());
    if form.is_null() {
        return core::ptr::null_mut();
    }
    ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlById, id as u32 as isize, 0) as Cpp
}

/// A string list shell's member `op` (`a` its argument) on its Rust list (0 for a control that is no list).
fn list_member(ctl: Cpp, op: u32, a: isize) -> i64 {
    use crate::screens::shells_tech as t;
    use ee_ui::direct::{list_call, list_op};
    use ee_ui::listobj::EeUiListCall as L;
    use ee_ui::obj::EeUiOp as O;
    let call = |c: L, a: isize| list_call(ctl, c, a, 0).unwrap_or(0) as i64;
    let op_ = |o: O, a: isize, b: isize, c: isize| list_op(ctl, o, a, b, c).map_or(0, |r| r.0) as i64;
    match op {
        crate::screens::shells::EE_SCREENS_SH_SCROLL_CAPTURED => call(L::ScrollBarCaptured, 0),
        // the visible lines (first | end << 32: EESEUITechListBox::CopyData's range)
        t::EE_SCREENS_SH_LIST_VIEW => {
            let lines = op_(O::ListNumLines, 0, 0, 0);
            if call(L::ScrollBar, 0) == 0 {
                return lines << 32;
            }
            let first = call(L::DisplayLine, 0) as u32;
            first as i64 | ((call(L::NumberLinesDisplayed, 0) as u32).wrapping_add(first) as i64) << 32
        }
        t::EE_SCREENS_SH_LIST_DELETE_ALL => op_(O::ListDeleteAll, 0, 0, 0),
        t::EE_SCREENS_SH_LIST_APPEND_BYTES => op_(O::ListAppendText, a, 0, 0),
        t::EE_SCREENS_SH_LIST_LINE_COUNT => op_(O::ListLineCount, 0, 0, 0),
        t::EE_SCREENS_SH_LIST_START_LINE => call(L::SetScrollValue, a),
        // ChangeSelectionIndex(a, no event, scrolled to)
        _ => op_(O::ListChangeSelection, a as u32 as isize, 0, 1),
    }
}

/// The C++ host: a base class's virtual (`EE_SCREENS_SH_BASE + v`, a form's `EE_SCREENS_SH_FORM_BASE + v`), a form's
/// own virtual (`EE_SCREENS_SH_FORM_SELF`), else `ee_screenscpp_shell`'s cases.
///
/// # Safety
/// `ctl` is the shell's live control (a form shell's `UIForm*`).
fn cpp_shell(ctl: Cpp, op: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
    use crate::screens::shells::{EE_SCREENS_SH_BASE, EE_SCREENS_SH_FORM_BASE, EE_SCREENS_SH_FORM_SELF};
    if op >= EE_SCREENS_SH_FORM_BASE {
        crate::screens::list_kinds::shell_form_base(ctl, op - EE_SCREENS_SH_FORM_BASE, a, b, f)
    } else if op == EE_SCREENS_SH_FORM_SELF {
        crate::screens::list_kinds::shell_form_self(ctl, a as u32)
    } else if op >= EE_SCREENS_SH_BASE {
        crate::screens::ctl_slots::shell_base(ctl, op - EE_SCREENS_SH_BASE, a, b, f)
    } else if op == crate::screens::shells_unit::EE_SCREENS_SH_SELF {
        crate::screens::ctl_slots::shell_self(ctl, a as u32)
    } else if matches!(
        op,
        crate::screens::shells_files::EE_SCREENS_SH_FILE_PATH_RELEASE
            | crate::screens::shells_editor::EE_SCREENS_SH_BITMAP_RELEASE
            | crate::screens::shells_paint::EE_SCREENS_SH_ACTION_RELEASE
            | crate::screens::shells_seditor::EE_SCREENS_SH_SE_ACTION_RELEASE
    ) {
        // a path's, a bitmap's or an action's release (UReferenceCounter's: Rust's)
        crate::screens::obj_direct::ref_release(a as usize);
        0
    } else if let Some(r) = crate::screens::obj_direct::shell_op(ctl as usize, op, a, b, f) {
        // a toolkit control's, a bitmap's or the game window's (LLE/UI round 13)
        r
    } else if let Some(r) = crate::screens::tk_direct::shell_case(ctl as usize, op, a, b, f) {
        // a combo box's, a slider's, a label's, a button's, the mouse's, a sound's (LLE/UI round 13, fork U2)
        r
    } else {
        // the remaining shell host cases answered in Rust (UI round 15, fork A; PAINT_NEW in round 23)
        crate::screens::ui15a_direct::shell_case(ctl as usize, op, a, b, f).unwrap_or_default()
    }
}

/// The live shells by control (the shells' Rust for a Rust caller that holds the control).
static SHELLS: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

fn shells() -> std::sync::MutexGuard<'static, BTreeMap<usize, usize>> {
    SHELLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The shell of the control `ctl` freed (its destructor's part; nothing for a control that is not a shell).
pub(crate) fn free_at(ctl: Cpp) {
    let s = shells().get(&(ctl as usize)).copied();
    if let Some(s) = s {
        // SAFETY: a registered shell lives until this free
        unsafe { ee_screens_shell_free(s as *mut EeScreensShell) };
    }
}

/// The kind's op `op` on the shell control `ctl` (`None` when `ctl` is not a shell). No lock is held across the call.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn op_of(ctl: Cpp, op: u32, a: i64, b: i64) -> Option<i64> {
    let s = shells().get(&(ctl as usize)).copied()? as *const EeScreensShell;
    let mut f = [0.0f32; 4];
    // SAFETY: a registered shell lives until its free
    let s = unsafe { &*s };
    Some(s.kind.op(&Ctx { ctl: s.ctl, host: &CppHost }, op, a, b, &mut f))
}

/// The kind's override of the virtual `v` on the shell control `ctl` (`None`: `ctl` is no shell, or its kind does
/// not override `v`; the shells' string list's once-virtual members: screens list_kinds.rs).
pub(crate) fn virt_of(ctl: Cpp, v: u32, a: i64, b: i64) -> Option<i64> {
    virt_of_f(ctl, v, a, b, &mut [0.0f32; 4])
}

/// [`virt_of`] with the floats `f` (a point's x and y).
pub(crate) fn virt_of_f(ctl: Cpp, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> Option<i64> {
    let s = shells().get(&(ctl as usize)).copied()? as *const EeScreensShell;
    // SAFETY: a registered shell lives until its free
    let s = unsafe { &*s };
    if (s.kind.overrides() >> v) & 1 == 0 {
        return None;
    }
    Some(s.kind.virt(&Ctx { ctl: s.ctl, host: &CppHost }, v, a, b, f))
}

/// A shell's constructor: the kind `kind` of the control `ctl`, made from `args[0..n]`; NULL for an unknown kind.
///
/// # Safety
/// `args` holds `n` words (or is NULL with `n` 0).
pub unsafe fn ee_screens_shell_new(kind: u32, ctl: *mut c_void, args: *const i64, n: u32) -> *mut EeScreensShell {
    let args = if args.is_null() || n == 0 {
        &[][..]
    } else {
        // SAFETY: the contract
        unsafe { core::slice::from_raw_parts(args, n as usize) }
    };
    let Some(k) = make_kind(kind, args) else {
        return core::ptr::null_mut();
    };
    let s = Box::into_raw(Box::new(EeScreensShell { ctl, kind: k }));
    shells().insert(ctl as usize, s as usize);
    s
}

/// A shell's `Make`: the kind made (`ee_screens_shell_new`), stored at `*state` with its override mask at `*over`,
/// then its constructor body run (`ee_screens_shell_init`: the body may reach the shell through its control, so the
/// stores come first).
///
/// # Safety
/// `state` and `over` are the shell's members; `args` holds `n` words (or is NULL with `n` 0).
pub unsafe fn ee_screens_shell_make(
    state: *mut *mut EeScreensShell,
    over: *mut u64,
    kind: u32,
    ctl: *mut c_void,
    args: *const i64,
    n: u32,
) {
    // SAFETY: the contract
    unsafe {
        let s = ee_screens_shell_new(kind, ctl, args, n);
        *state = s;
        *over = ee_screens_shell_overrides(s);
        ee_screens_shell_init(s);
    }
}

/// `EEUIShell::Op`: the kind's op on the shell whose control (a form shell's `UIForm*`) is at `ctl`, 0 when none is.
/// `f` is NULL or four floats.
///
/// # Safety
/// `f` is NULL or four floats.
pub unsafe fn ee_screens_shell_op_at(ctl: *const c_void, op: u32, a: i64, b: i64, f: *mut f32) -> i64 {
    let Some(s) = shells().get(&(ctl as usize)).copied() else {
        return 0;
    };
    // SAFETY: a registered shell lives until its free; the contract
    unsafe { ee_screens_shell_op(s as *const EeScreensShell, op, a, b, f) }
}

/// The kind's override mask (`EE_SCREENS_SV_*` bits).
///
/// # Safety
/// `s` is NULL or a live shell.
pub unsafe fn ee_screens_shell_overrides(s: *const EeScreensShell) -> u64 {
    // SAFETY: the contract
    unsafe { s.as_ref() }.map_or(0, |s| s.kind.overrides())
}

/// The kind's constructor body.
///
/// # Safety
/// `s` is NULL or a live shell.
pub unsafe fn ee_screens_shell_init(s: *const EeScreensShell) {
    // SAFETY: the contract
    if let Some(s) = unsafe { s.as_ref() } {
        s.kind.init(&Ctx { ctl: s.ctl, host: &CppHost });
    }
}

/// The kind's own method `op` (`EE_SCREENS_SKOP_*`).
///
/// # Safety
/// `s` is NULL or a live shell; `f` is NULL or four floats.
pub unsafe fn ee_screens_shell_op(s: *const EeScreensShell, op: u32, a: i64, b: i64, f: *mut f32) -> i64 {
    // SAFETY: the contract
    let Some(s) = (unsafe { s.as_ref() }) else {
        return 0;
    };
    let mut buf = [0.0f32; 4];
    if !f.is_null() {
        // SAFETY: four floats
        buf.copy_from_slice(unsafe { core::slice::from_raw_parts(f, 4) });
    }
    let r = s.kind.op(&Ctx { ctl: s.ctl, host: &CppHost }, op, a, b, &mut buf);
    if !f.is_null() {
        // SAFETY: four floats
        unsafe { core::slice::from_raw_parts_mut(f, 4) }.copy_from_slice(&buf);
    }
    r
}

/// The deleted class's name (NUL-terminated, static).
///
/// # Safety
/// `s` is NULL or a live shell.
pub unsafe fn ee_screens_shell_name(s: *const EeScreensShell) -> *const c_char {
    // SAFETY: the contract
    unsafe { s.as_ref() }.map_or(c"EEUIShell".as_ptr(), |s| s.kind.name().as_ptr())
}

/// The shell's destructor.
///
/// # Safety
/// `s` is NULL or a shell made by `ee_screens_shell_new`, not used again.
pub unsafe fn ee_screens_shell_free(s: *mut EeScreensShell) {
    if s.is_null() {
        return;
    }
    {
        let mut m = shells();
        // SAFETY: the contract
        let ctl = unsafe { (*s).ctl } as usize;
        if m.get(&ctl) == Some(&(s as usize)) {
            m.remove(&ctl);
        }
    }
    // SAFETY: made by Box::into_raw
    let s = unsafe { Box::from_raw(s) };
    s.kind.free(&Ctx { ctl: s.ctl, host: &CppHost });
}
