//! The direct path from the game's Rust to the toolkit's objects (R6 game screens B, round 2).
//!
//! Every toolkit class the game's screens call is a C++ shell over a Rust object (`mRust`, or the record its base
//! is). The screens' Rust (`ee_screens`) holds only the C++ pointers the toolkit hands out (a form, a control, a
//! group, a background), and used to make one C++ hop per call (`EEScreens.cpp`'s host cases) for the C++ forwarder
//! to reach the Rust object again. This module closes the loop: each Rust object's constructor records its C++
//! object here ([`put`], the destructor [`forget`]s it), so a Rust caller turns a C++ pointer into the Rust object
//! and makes the same inward call the C++ forwarder makes (`ee_ui_*_call` with the same arguments).
//!
//! The virtuals a game class may override (`SetDisplayMode`, `SetDirty`, `ReleaseCapturedMouse`, `SetBgOpacity`,
//! `TabbedTo`) still go through the C++ object: [`control_virtual`] is an op on the control record's host
//! (`UIControl::HostOp`), which makes the virtual call, so an override runs.
//!
//! Lookups hold the registry's lock only for the lookup: no lock is held across a call into an object (the calls
//! out re-enter, and may make or destroy controls).

use core::any::Any;
use core::ffi::c_void;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::bgobj::{ee_ui_bg_call, EeUiBackgroundFields, EeUiBgCall};
use crate::buttonobj::{EeUiButton, EeUiButtonCall};
use crate::comboobj::{ee_ui_combo_call, EeUiCombo, EeUiComboCall};
use crate::controlobj::{ee_ui_control_call, EeUiControlCall, EeUiControlFields};
use crate::editobj::{ee_ui_edit_call, EeUiEdit, EeUiEditCall};
use crate::formobj::{ee_ui_form_call, EeUiFormCall, FormRef};
use crate::graphobj::EeUiGraph;
use crate::groupobj::{EeUiEntityGroup, EeUiEntityGroupCall};
use crate::labelobj::{ee_ui_label_call, EeUiLabel, EeUiLabelCall};
use crate::listobj::{ee_ui_list_call, EeUiList, EeUiListCall};
use crate::managerobj::{ee_ui_manager_call, EeUiManagerCall, ManagerRef};
use crate::obj::EeUiOp;
use crate::sliderobj::{EeUiSlider, EeUiSliderCall};
use crate::statusobj::{EeUiStatusBar, EeUiStatusBarCall};

/// What a registered Rust object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `UIForm`'s [`EeUiForm`].
    Form,
    /// `UIManager`'s [`EeUiManager`].
    Manager,
    /// `UIEntityGroup`'s [`EeUiEntityGroup`].
    Group,
    /// `UIBackground`'s base record ([`EeUiBackgroundFields`]).
    Background,
    /// `UIControl`'s base record ([`EeUiControlFields`]).
    Control,
    /// `UIButton`'s [`EeUiButton`] (and its subclasses': check box, radio button, blinking button...).
    Button,
    /// `UIComboBox`'s [`EeUiCombo`].
    Combo,
    /// `UITextLabel`'s [`EeUiLabel`].
    Label,
    /// `UIEditBox`'s [`EeUiEdit`].
    Edit,
    /// `UISlider`'s [`EeUiSlider`].
    Slider,
    /// `UIGraph`'s [`EeUiGraph`] (the line graph's and the post-game summary's).
    Graph,
    /// `UIListBox<T>`'s [`EeUiList`] (every instantiation; its lines too, UI round 15).
    List,
    /// `UIStatusBar`'s [`EeUiStatusBar`].
    StatusBar,
    /// `UIScrollBar`'s [`EeUiScrollBar`](crate::scrollbarobj::EeUiScrollBar).
    ScrollBar,
    /// `UIControlsTable`'s [`EeUiControlsTable`](crate::tableobj::EeUiControlsTable).
    Table,
    /// `UIHotKey`'s [`EeUiHotKey`](crate::hotkeyobj::EeUiHotKey).
    HotKey,
    /// `UIFileListBox`'s and `UIFileComboBox`'s [`EeUiFileList`](crate::filelistobj::EeUiFileList) (their own `mRust`).
    FileList,
}

/// The C++ pointer of a toolkit object (`UIForm*`, `UIControl*`, ...).
pub type Cpp = *mut c_void;

/// Typed registry entry for a live `EeUiControlFields` record.
struct ControlRecord(usize);

/// Typed registry entry for a live `EeUiBackgroundFields` record.
struct BackgroundRecord(usize);

struct Registry {
    /// (C++ object, kind) -> typed shared Rust object (`Arc<T>`).
    refs: BTreeMap<(usize, Kind), Arc<dyn Any + Send + Sync>>,
    /// The last manager made (the game makes one: `gUIManager`), for a call with no form.
    manager: usize,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { refs: BTreeMap::new(), manager: 0 });

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Registers a control's base record in [`direct`](self).
pub(crate) fn put_control(cpp: *const c_void, rec: *mut EeUiControlFields) {
    if !cpp.is_null() && !rec.is_null() {
        put_ref(Kind::Control, cpp, Arc::new(ControlRecord(rec as usize)));
    }
}

/// Removes a control's base record from [`direct`](self).
pub(crate) fn forget_control(cpp: *const c_void) {
    forget_cpp(Kind::Control, cpp);
}

/// Registers a background's base record in [`direct`](self).
pub(crate) fn put_background(cpp: *const c_void, rec: *mut EeUiBackgroundFields) {
    if !cpp.is_null() && !rec.is_null() {
        put_ref(Kind::Background, cpp, Arc::new(BackgroundRecord(rec as usize)));
    }
}

/// Removes a background's base record from [`direct`](self).
pub(crate) fn forget_background(cpp: *const c_void) {
    forget_cpp(Kind::Background, cpp);
}

/// The list box `control`'s Rust list (`None` for another control).
pub fn list(control: Cpp) -> Option<crate::listobj::ListRef> {
    get_ref::<EeUiList>(Kind::List, control)
}

/// A string list's owned `GEText*` (`0`: `mText`, `1`: `mCopiedText`).
pub fn list_text(control: Cpp, index: usize) -> usize {
    list(control).map_or(0, |o| o.text_at(index))
}

/// A string list's `mCopyLineArray[index]` (`UWideString*`).
pub fn list_copy_line(control: Cpp, index: usize) -> usize {
    list(control).map_or(0, |o| o.copy_line_at(index))
}

/// Records that the C++ object `cpp` has the typed Rust object `obj` of `kind`.
pub(crate) fn put_ref<T: Any + Send + Sync + 'static>(kind: Kind, cpp: *const c_void, obj: Arc<T>) {
    if cpp.is_null() {
        return;
    }
    let mut r = registry();
    r.refs.insert((cpp as usize, kind), obj);
    if kind == Kind::Manager {
        r.manager = cpp as usize;
    }
}

/// A constructor's new typed object `obj`, recorded for its C++ object `cpp` ([`put_ref`]) and handed back.
pub(crate) fn made_ref<T: Any + Send + Sync + 'static>(kind: Kind, cpp: *mut c_void, obj: Arc<T>) -> Arc<T> {
    put_ref(kind, cpp, obj.clone());
    obj
}

/// Drops the typed Rust object for `(cpp, kind)` from the registry.
pub(crate) fn forget_cpp(kind: Kind, cpp: *const c_void) {
    if cpp.is_null() {
        return;
    }
    let mut r = registry();
    r.refs.remove(&(cpp as usize, kind));
    if kind == Kind::Manager && r.manager == cpp as usize {
        r.manager = 0;
    }
}

/// Looks up the typed Rust object of `kind` for `cpp` (logging a lookup check line when enabled).
pub fn get_ref<T: Any + Send + Sync + 'static>(kind: Kind, cpp: *const c_void) -> Option<Arc<T>> {
    if cpp.is_null() {
        return None;
    }
    let found = registry().refs.get(&(cpp as usize, kind)).cloned().and_then(|o| o.downcast::<T>().ok());
    check(kind, cpp, found.is_some());
    found
}

/// Looks up the typed Rust object of `kind` for `cpp` without logging a lookup check line.
pub(crate) fn peek_ref<T: Any + Send + Sync + 'static>(kind: Kind, cpp: *const c_void) -> Option<Arc<T>> {
    if cpp.is_null() {
        return None;
    }
    registry().refs.get(&(cpp as usize, kind)).cloned().and_then(|o| o.downcast::<T>().ok())
}

/// Whether the C++ object `cpp` has a Rust object of `kind` (no lookup check line: a dispatch by kind asks it of
/// every control).
pub fn is(kind: Kind, cpp: *const c_void) -> bool {
    if cpp.is_null() {
        return false;
    }
    registry().refs.contains_key(&(cpp as usize, kind))
}

// ---- the lookup check (round 3): `EE_DIRECT_CHECK=<file>` logs every lookup of a C++ object, found or missing,
// under the screens' op that made it ([`check_op`]); a missing non-NULL object of the kind an op expects is the
// bug class of round 2's backgrounds (a registry keyed by another pointer)

static CHECK: std::sync::OnceLock<Option<Mutex<std::fs::File>>> = std::sync::OnceLock::new();

fn check_file() -> Option<&'static Mutex<std::fs::File>> {
    CHECK
        .get_or_init(|| std::env::var_os("EE_DIRECT_CHECK").and_then(|p| std::fs::File::create(p).ok()).map(Mutex::new))
        .as_ref()
}

fn check_line(line: &str) {
    if let Some(f) = check_file() {
        use std::io::Write;
        let _ = writeln!(f.lock().unwrap_or_else(|e| e.into_inner()), "{line}");
    }
}

fn check(kind: Kind, cpp: *const c_void, found: bool) {
    if check_file().is_some() {
        check_line(&format!("{} {kind:?} {:#x}", if found { "found" } else { "MISSING" }, cpp as usize));
    }
}

/// The lookup check's op line: the screens' op `op` (an `EE_SCREENS_*` number) on `form` starts.
pub fn check_op(what: &str, op: u32) {
    if check_file().is_some() {
        check_line(&format!("{what} {op:#x}"));
    }
}

/// The manager a call on `form` uses: the form's (`GetManager()`), the game's for no form.
pub fn manager_of(form: Cpp) -> Cpp {
    if form.is_null() {
        return registry().manager as Cpp;
    }
    form_call(form, EeUiFormCall::Manager, 0, 0) as Cpp
}

fn buf() -> [f32; 4] {
    [0.0; 4]
}

// ---- the inward calls, by C++ pointer (0 / nothing for an unknown object, where the C++ would have crashed)

/// One of `UIManager`'s methods on the manager `manager`.
pub fn manager_call(manager: Cpp, call: EeUiManagerCall, a: isize, b: isize, c: isize) -> isize {
    manager_call_f(manager, call, a, b, c, &mut buf())
}

/// The Rust `UIManager` for `manager`, if registered.
pub fn manager(manager: Cpp) -> Option<ManagerRef> {
    get_ref(Kind::Manager, manager)
}

/// One of `UIManager`'s methods on the manager `manager`, with the float buffer `f`.
pub fn manager_call_f(manager: Cpp, call: EeUiManagerCall, a: isize, b: isize, c: isize, f: &mut [f32; 4]) -> isize {
    let Some(m) = self::manager(manager) else {
        return 0;
    };
    // SAFETY: a live manager (registered between its construction and destruction)
    unsafe { ee_ui_manager_call(&m, call, a, b, c, f.as_mut_ptr()) }
}

/// The manager's `GetFormByID(id)`.
pub fn form_by_id(manager: Cpp, id: u32) -> Cpp {
    manager_call(manager, EeUiManagerCall::FormById, id as isize, 0, 0) as Cpp
}

/// The manager's `GetCurrentForm()`, or null if the stack is empty.
pub fn manager_current_form(manager: Cpp) -> Cpp {
    self::manager(manager).map_or(core::ptr::null_mut(), |m| m.current_form_ptr())
}

/// The manager's `GetStackedForm(index)`, or null if out of bounds.
pub fn manager_stacked_form(manager: Cpp, index: usize) -> Cpp {
    self::manager(manager).map_or(core::ptr::null_mut(), |m| m.stacked_form_ptr(index))
}

/// Whether `form` is currently visible in `manager`.
pub fn manager_is_form_visible(manager: Cpp, form: Cpp) -> bool {
    self::manager(manager).is_some_and(|m| m.is_form_visible(form))
}

/// The Rust `UIForm` for `form`, if registered.
pub fn form(form: Cpp) -> Option<FormRef> {
    get_ref(Kind::Form, form)
}

/// The form's current screen rectangle, if registered.
pub fn form_rect(form: Cpp) -> Option<crate::rect::UiRect> {
    self::form(form).map(|o| o.rectangle())
}

/// One of `UIForm`'s methods on `form`, with the float buffer `f`.
pub fn form_call_f(form: Cpp, call: EeUiFormCall, a: isize, b: isize, f: &mut [f32; 4]) -> isize {
    let Some(o) = self::form(form) else {
        return 0;
    };
    // SAFETY: a live form
    unsafe { ee_ui_form_call(&o, call, a, b, f.as_mut_ptr()) }
}

/// One of `UIForm`'s methods on `form`.
pub fn form_call(form: Cpp, call: EeUiFormCall, a: isize, b: isize) -> isize {
    form_call_f(form, call, a, b, &mut buf())
}

/// The form's `GetControl(index)`.
pub fn control(form: Cpp, index: u32) -> Cpp {
    form_call(form, EeUiFormCall::Control, index as isize, 0) as Cpp
}

/// The form's `GetControlByID(id)`, or null if not found.
pub fn form_control_by_id(form: Cpp, id: u32) -> Cpp {
    self::form(form).map_or(core::ptr::null_mut(), |o| o.control_by_id_ptr(id))
}

/// The form's `GetBackgroundByID(id)`, or null if not found.
pub fn form_background_by_id(form: Cpp, id: u32) -> Cpp {
    self::form(form).map_or(core::ptr::null_mut(), |o| o.background_by_id_ptr(id))
}

/// The form's `GetEntityGroupById(id)`, or null if not found.
pub fn form_entity_group_by_id(form: Cpp, id: u32) -> Cpp {
    self::form(form).map_or(core::ptr::null_mut(), |o| o.entity_group_by_id_ptr(id))
}

/// The form's current mouse location `(x, y)`, if registered.
pub fn form_mouse_location(form: Cpp) -> Option<(f32, f32)> {
    self::form(form).map(|o| o.mouse_location())
}

/// The Rust `UIHotKey` for `key`, if registered.
pub fn hotkey(key: Cpp) -> Option<crate::hotkeyobj::HotKeyRef> {
    get_ref(Kind::HotKey, key)
}

/// One of `UIHotKey`'s methods on `key`.
pub fn hotkey_call(key: Cpp, call: crate::hotkeyobj::EeUiHotKeyCall, a: isize, b: isize) -> isize {
    hotkey(key).map_or(0, |hk| hk.call(call, a, b))
}

/// The Rust `UIControlsTable` for `table`, if registered.
pub fn table(table: Cpp) -> Option<crate::tableobj::TableRef> {
    get_ref(Kind::Table, table)
}

/// The control's record, or NULL.
pub fn fields(control: Cpp) -> *mut EeUiControlFields {
    get_ref::<ControlRecord>(Kind::Control, control).map_or(core::ptr::null_mut(), |r| r.0 as *mut EeUiControlFields)
}

/// One of `UIControl`'s base methods on `control`.
pub fn control_call(control: Cpp, call: EeUiControlCall, a: isize, b: isize) -> isize {
    control_call_f(control, call, a, b, &mut buf())
}

/// One of `UIControl`'s base methods on `control`, with the float buffer `f`.
pub fn control_call_f(control: Cpp, call: EeUiControlCall, a: isize, b: isize, f: &mut [f32; 4]) -> isize {
    let r = fields(control);
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live control record
    unsafe { ee_ui_control_call(r, call, a, b, f.as_mut_ptr()) }
}

/// An op on the control's C++ object through its record's host (`UIControl::HostOp`): the virtuals (`SetDirty`,
/// `SetDisplayMode`, `ReleaseMouse`, `SetBgOpacity`, `CtlTabbedTo`) and the event references (`FormEventCall`).
pub fn control_virtual(control: Cpp, op: EeUiOp, a: isize, b: isize, f: &mut [f32; 4]) -> isize {
    let r = fields(control);
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live control record; the host is read before the call (it may re-enter)
    let (host, cpp) = unsafe { ((*r).mHost, (*r).mCpp) };
    match host {
        // SAFETY: the record's host and its object
        Some(h) => unsafe { h(cpp, op, a, b, 0, 0, f.as_mut_ptr()) },
        None => 0,
    }
}

/// A field of the control's record (`GetId()`, `GetIndex()`...), read afresh.
/// `dynamic_cast<T*>(control) != NULL` for `class`'s `T`, by the control's kind (LLE/UI round 10's
/// [`EeUiControlKind::is_a`]; false for NULL or an unregistered control).
pub fn control_is(control: Cpp, class: crate::controlobj::EeUiControlKind) -> bool {
    with_fields(control, |r| r.mControlKind.is_a(class)).unwrap_or(false)
}

pub fn with_fields<R>(control: Cpp, read: impl FnOnce(&mut EeUiControlFields) -> R) -> Option<R> {
    let r = fields(control);
    if r.is_null() {
        return None;
    }
    // SAFETY: a live control record; no call out while the reference lives
    Some(read(unsafe { &mut *r }))
}

/// One of `UIButton`'s (or a subclass's) methods; `None` when `control` is not a button.
pub fn button_call(control: Cpp, call: EeUiButtonCall, a: isize, b: isize) -> Option<isize> {
    button_call_f(control, call, a, b, &mut buf())
}

/// Invokes the virtual `ButtonUp()` on a button control (reaches shell overrides such as `EEUIFError` buttons).
pub fn button_virtual_up(control: Cpp) {
    if let Some(b) = get_ref::<EeUiButton>(Kind::Button, control) {
        b.dispatch_button_up();
    }
}

/// The button's attached `UITextLabel*` (`GetTextLabel()`), or null if none / not a button.
pub fn button_text_label(control: Cpp) -> Cpp {
    get_ref::<EeUiButton>(Kind::Button, control).map_or(core::ptr::null_mut(), |b| b.label())
}
/// One of `UIComboBox`'s methods; `None` when `control` is not a combo box.
pub fn combo_call(control: Cpp, call: EeUiComboCall, a: isize, b: isize) -> Option<isize> {
    combo_call_f(control, call, a, b, &mut buf())
}

/// One of `UIComboBox`'s methods with the float buffer `f`; `None` when `control` is not a combo box.
pub fn combo_call_f(control: Cpp, call: EeUiComboCall, a: isize, b: isize, f: &mut [f32; 4]) -> Option<isize> {
    let o = get_ref::<EeUiCombo>(Kind::Combo, control)?;
    // SAFETY: a live combo box
    Some(unsafe { ee_ui_combo_call(&o, call, a, b, f.as_mut_ptr()) })
}

/// `combo->GetCurrentSelection(out)` (0 on success, 9 when -1 or not a combo box).
///
/// # Safety
/// `out` is writable.
pub unsafe fn combo_current_selection(control: Cpp, out: *mut u32) -> i32 {
    // SAFETY: the contract
    unsafe {
        match get_ref::<EeUiCombo>(Kind::Combo, control) {
            Some(c) => crate::comboobj::ee_ui_combo_current_selection(&c, out),
            None => {
                *out = u32::MAX;
                9
            }
        }
    }
}

/// `combo->GetGEText()` (NULL when `control` is not a combo box).
pub fn combo_ge_text(control: Cpp) -> *mut c_void {
    get_ref::<EeUiCombo>(Kind::Combo, control)
        .map_or(core::ptr::null_mut(), |c| crate::comboobj::ee_ui_combo_ge_text(&c))
}
/// One of `UITextLabel`'s methods; `None` when `control` is not a label.
pub fn label_call(control: Cpp, call: EeUiLabelCall, a: isize, b: isize) -> Option<isize> {
    label_call_f(control, call, a, b, &mut buf())
}
/// One of `UISlider`'s methods; `None` when `control` is not a slider.
pub fn slider_call(control: Cpp, call: EeUiSliderCall, a: isize, b: isize) -> Option<isize> {
    let o = get_ref::<EeUiSlider>(Kind::Slider, control)?;
    let mut f = buf();
    Some(o.call_f(call, a, b, &mut f))
}

/// One of `UISlider`'s methods with the float buffer `f`; `None` when `control` is not a slider.
pub fn slider_call_f(control: Cpp, call: EeUiSliderCall, a: isize, b: isize, f: &mut [f32; 4]) -> Option<isize> {
    let o = get_ref::<EeUiSlider>(Kind::Slider, control)?;
    Some(o.call_f(call, a, b, f))
}

/// One of `UIButton`'s (or a subclass's) methods with the float buffer `f`; `None` when `control` is not a button.
pub fn button_call_f(control: Cpp, call: EeUiButtonCall, a: isize, b: isize, f: &mut [f32; 4]) -> Option<isize> {
    let o = get_ref::<EeUiButton>(Kind::Button, control)?;
    Some(o.call_f(call, a, b, f))
}

/// `control->SetBgOpacity(v[0])` (`color` false) or `SetBgColor(GEColor(v[0], v[1], v[2]))`: the override of the
/// control's kind, else UIControl's (the C++ inline's `ee_ui_control_virt`; only toolkit classes override them).
/// (lle_chains.rs `virt_bg`'s dispatch: a combo box ignores both, a scroll bar has its own.)
pub fn control_set_bg(control: Cpp, color: bool, mut v: [f32; 4]) {
    use crate::scrollbarobj::{ee_ui_scroll_bar_call_f, EeUiScrollBar, EeUiScrollBarCall as B};
    if is(Kind::Combo, control) {
        return;
    }
    if is(Kind::ScrollBar, control) {
        if let Some(bar) = get_ref::<EeUiScrollBar>(Kind::ScrollBar, control) {
            let call = if color { B::SetBgColor } else { B::SetBgOpacity };
            ee_ui_scroll_bar_call_f(&bar, call, 0, 0, &v);
        }
        return;
    }
    let call = if color { EeUiControlCall::SetBgColor } else { EeUiControlCall::SetBgOpacity };
    control_call_f(control, call, 0, 0, &mut v);
}

/// One of `UITextLabel`'s methods with the float buffer `f`; `None` when `control` is not a label.
pub fn label_call_f(control: Cpp, call: EeUiLabelCall, a: isize, b: isize, f: &mut [f32; 4]) -> Option<isize> {
    let o = get_ref::<EeUiLabel>(Kind::Label, control)?;
    // SAFETY: a live label
    Some(unsafe { ee_ui_label_call(&o, call, a, b, f.as_mut_ptr()) })
}

/// One of `UIStatusBar`'s methods with the float buffer `f`; `None` when `control` is not a status bar.
pub fn status_call(control: Cpp, call: EeUiStatusBarCall, a: isize, b: isize, f: &mut [f32; 4]) -> Option<isize> {
    let o = get_ref::<EeUiStatusBar>(Kind::StatusBar, control)?;
    Some(crate::statusobj::ee_ui_status_bar_call_f(&o, call, a, b, f))
}

/// The status bar `control`'s bar colour (`SetStatusBarColor`'s); `None` when `control` is not a status bar.
pub fn status_bar_color(control: Cpp) -> Option<[f32; 3]> {
    get_ref::<EeUiStatusBar>(Kind::StatusBar, control).map(|o| o.bar_color())
}

/// One of `UIEditBox`'s methods; `None` when `control` is not an edit box.
pub fn edit_call(control: Cpp, call: EeUiEditCall, a: isize, b: isize) -> Option<isize> {
    let o = get_ref::<EeUiEdit>(Kind::Edit, control)?;
    let mut f = buf();
    // SAFETY: a live edit box
    Some(unsafe { ee_ui_edit_call(&o, call, a, b, 0, 0, f.as_mut_ptr()) })
}

/// One of `UIEntityGroup`'s methods on the group `group`.
pub fn group_call(group: Cpp, call: EeUiEntityGroupCall, a: isize) -> isize {
    get_ref::<EeUiEntityGroup>(Kind::Group, group).map_or(0, |g| g.call(call, a))
}

/// The background's record, or NULL.
pub(crate) fn background_fields(background: Cpp) -> *mut EeUiBackgroundFields {
    get_ref::<BackgroundRecord>(Kind::Background, background)
        .map_or(core::ptr::null_mut(), |r| r.0 as *mut EeUiBackgroundFields)
}

/// Reads fields of the background `background`'s record, or `None` if unregistered.
pub fn with_background<R>(background: Cpp, read: impl FnOnce(&EeUiBackgroundFields) -> R) -> Option<R> {
    with_background_mut(background, |r| read(r))
}

/// Changes fields of the background `background`'s record, or `None` if unregistered.
pub fn with_background_mut<R>(background: Cpp, change: impl FnOnce(&mut EeUiBackgroundFields) -> R) -> Option<R> {
    let r = background_fields(background);
    if r.is_null() {
        return None;
    }
    // SAFETY: a live background record (the UI thread's); no call out while the reference lives
    Some(change(unsafe { &mut *r }))
}

/// One of `UIBackground`'s methods on `background` with the float buffer `f`.
pub fn background_call_f(background: Cpp, call: EeUiBgCall, a: isize, b: isize, f: &mut [f32; 4]) -> isize {
    let r = background_fields(background);
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live background record
    unsafe { ee_ui_bg_call(r, call, a, b, f.as_mut_ptr()) }
}

/// One of `UIBackground`'s methods on the background `background`.
pub fn background_call(background: Cpp, call: EeUiBgCall, a: isize, b: isize) -> isize {
    background_call_f(background, call, a, b, &mut buf())
}

/// One of `UIListBox`'s methods on the list `control`; `None` when `control` is not a list box.
pub fn list_call(control: Cpp, call: EeUiListCall, a: isize, b: isize) -> Option<isize> {
    let o = list(control)?;
    let mut f = buf();
    // SAFETY: a live list box
    Some(unsafe { ee_ui_list_call(&o, call, a, b, f.as_mut_ptr()) })
}

/// An op on the list `control`: the lines' count, text and selection answered by the Rust list, the virtuals
/// through its per-type host (`UIListBoxRust<T>::Op`); the result and the float buffer; `None` when `control` is
/// not a list box.
pub fn list_op(control: Cpp, op: EeUiOp, a: isize, b: isize, c: isize) -> Option<(isize, [f32; 4])> {
    let o = list(control)?;
    let mut f = buf();
    let r = o.direct_op(op, a, b, c, &mut f);
    Some((r, f))
}

/// The class of the list box `control` (`None` for another control).
pub fn list_kind(control: Cpp) -> Option<crate::listobj::EeUiListKind> {
    list(control).map(|o| o.kind())
}

/// The list `control`'s line `index` (`GetData(index)` of a `UIListBox<UWideString>`), `None` past the end or for
/// another control.
pub fn list_line(control: Cpp, index: isize) -> Option<Vec<u8>> {
    let (p, _) = list_op(control, EeUiOp::ListLineText, index, 0, 0)?;
    // SAFETY: the line's NUL-terminated bytes (or NULL)
    (p != 0).then(|| unsafe { c_bytes(p as *const c_void) })
}

/// The combo box `control`'s drop-down list (its `UILBString*`), NULL when `control` is not a combo box.
pub fn combo_list(control: Cpp) -> Cpp {
    get_ref::<EeUiCombo>(Kind::Combo, control).map_or(core::ptr::null_mut(), |c| c.list_cpp() as Cpp)
}

/// Whether the combo box `control`'s drop-down list is open (false when `control` is not a combo box).
pub fn combo_list_open(control: Cpp) -> bool {
    get_ref::<EeUiCombo>(Kind::Combo, control).is_some_and(|c| c.is_list_open())
}

/// The graph `control` (a `UIGraph`) handed to `f`; `None` when `control` is not a graph.
pub fn with_graph<R>(control: Cpp, f: impl FnOnce(&EeUiGraph) -> R) -> Option<R> {
    let g = get_ref::<EeUiGraph>(Kind::Graph, control)?;
    Some(f(&g))
}

/// A toolkit control made by its class's constructor over `args` (the controls table's makers, `TblMake`; LLE/UI
/// round 5): the C++ object (its `UIControl*`); NULL in a build without the C++.
pub fn make(args: &crate::tableobj::EeUiTableMake) -> Cpp {
    #[cfg(not(test))]
    {
        let (a, null) = (args as *const crate::tableobj::EeUiTableMake as isize, core::ptr::null_mut());
        crate::lle_hosts::table_make(null, a, 0, 0, 0, &mut []) as Cpp
    }
    #[cfg(test)]
    {
        let _ = args;
        core::ptr::null_mut()
    }
}

/// `delete control` (a `UIControl*` no form holds); nothing in a build without the C++.
pub fn control_delete(control: Cpp) {
    #[cfg(not(test))]
    crate::lle_hosts::makers::control_delete(control);
    #[cfg(test)]
    let _ = control;
}

/// `delete key` (a `UIHotKey*`); nothing in a build without the C++.
pub fn hot_key_delete(key: Cpp) {
    #[cfg(not(test))]
    crate::lle_hosts::makers::hot_key_delete(key);
    #[cfg(test)]
    let _ = key;
}

/// `new UIHotKey` (`UIHotKey*`); NULL in a build without the C++.
pub fn hot_key_new() -> Cpp {
    #[cfg(not(test))]
    return crate::lle_hosts::makers::hot_key_new();
    #[cfg(test)]
    core::ptr::null_mut()
}

// ---- the kind tests (the C++ `dynamic_cast`s of a control the toolkit made; LLE/UI round 5): each answered by the
// control's Rust record, without a lookup check line (a test asks it of controls of every kind)

/// The Rust button of `control` when it is a `UIRadioButton` (its record a radio button's), else `None`.
pub fn radio(control: Cpp) -> Option<crate::buttonobj::ButtonRef> {
    peek_ref::<EeUiButton>(Kind::Button, control).filter(|b| b.is_radio())
}

/// `dynamic_cast<UIRadioButton*>(control) != NULL`.
pub fn is_radio(control: Cpp) -> bool {
    radio(control).is_some()
}

/// `dynamic_cast<UIBitmap*>(control) != NULL`: the control type only `UIBitmap`'s constructor gives.
pub fn is_bitmap(control: Cpp) -> bool {
    peek_ref::<ControlRecord>(Kind::Control, control).is_some_and(|r| {
        // SAFETY: a live control record
        let ty = unsafe { (*(r.0 as *const EeUiControlFields)).mControlType };
        ty == crate::ids::UIControlType::kControlTypeBitmap as u32
    })
}

/// `dynamic_cast<UIListBox<UWideString>*>(control) != NULL`: a list box whose lines are `UWideString`s.
pub fn is_string_list(control: Cpp) -> bool {
    peek_ref::<EeUiList>(Kind::List, control).is_some_and(|o| o.is_wide())
}

/// `dynamic_cast<UIFileComboBox*>(control) != NULL`: the file list record of a combo box.
pub fn is_file_combo(control: Cpp) -> bool {
    peek_ref::<crate::filelistobj::EeUiFileList>(Kind::FileList, control).is_some_and(|l| l.is_combo())
}

/// `UITextLabel::SetText(long)`'s text: `PlatIToA(value, 10)` (the sign, then the decimal digits).
pub fn label_number_text(value: i32) -> Vec<u8> {
    let mut t = value.to_string().into_bytes();
    t.push(0);
    t
}

/// A text as the C++'s `UWideString(std::string(bytes).c_str())` passes it on: cut at its first NUL, NUL-ended.
pub fn c_text(text: &[u8]) -> Vec<u8> {
    let n = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let mut t = text[..n].to_vec();
    t.push(0);
    t
}

/// The NUL-terminated bytes at `p` (none for NULL).
///
/// # Safety
/// `p` is NULL or a live NUL-terminated string.
pub unsafe fn c_bytes(p: *const c_void) -> Vec<u8> {
    if p.is_null() {
        return Vec::new();
    }
    // SAFETY: the contract
    unsafe { core::ffi::CStr::from_ptr(p as *const core::ffi::c_char) }.to_bytes().to_vec()
}

// ---- TEST ONLY: the harness's presentation bridge (tools/harness/presentation_bridge.c) finds these by name in the
// map (the manager's and forms' state is Rust's: managerobj.rs, formobj.rs): the UI lock it try-enters, the form
// stack, and a form's id and controls. The toolkit's unit keeps them linked (`/include:`).

/// The manager's UI lock (the one UpdateUI holds).
#[no_mangle]
pub extern "C" fn EETestUILock(manager: *mut c_void) -> *mut c_void {
    manager_call(manager, EeUiManagerCall::UiLock, 0, 0, 0) as *mut c_void
}
/// The number of forms on the manager's stack.
#[no_mangle]
pub extern "C" fn EETestUIFormCount(manager: *mut c_void) -> u32 {
    manager_call(manager, EeUiManagerCall::FormCount, 0, 0, 0) as u32
}
/// The stacked form `index`.
#[no_mangle]
pub extern "C" fn EETestUIForm(manager: *mut c_void, index: u32) -> *mut c_void {
    manager_call(manager, EeUiManagerCall::StackedForm, index as isize, 0, 0) as *mut c_void
}
/// The form's id.
#[no_mangle]
pub extern "C" fn EETestUIFormID(form: *mut c_void) -> u32 {
    form_call(form, EeUiFormCall::FormId, 0, 0) as u32
}
/// The form's control count.
#[no_mangle]
pub extern "C" fn EETestUIFormControlCount(form: *mut c_void) -> u32 {
    form_call(form, EeUiFormCall::ControlCount, 0, 0) as u32
}
/// The form's control `index`.
#[no_mangle]
pub extern "C" fn EETestUIFormControl(form: *mut c_void, index: u32) -> *mut c_void {
    control(form, index)
}
/// `kUIFormManagerPostGame` (lle/UIFormManager.h): the post-game summary's manager, Rust-made (LLE/UI round 12).
pub const FORM_MANAGER_POST_GAME: usize = 1;
/// `new EEPGSFormManager`: the manager's kind word alone (the class had no other member); the form deletes it
/// (lle_chains.rs `form_manager_delete`).
pub fn post_game_manager_new() -> usize {
    Box::into_raw(Box::new(FORM_MANAGER_POST_GAME)) as usize
}

/// Whether the control is exactly the class `name` (`EeUiControlKind::class_name`; the bridge compared vtables
/// before the control family lost them, LLE/UI round 11).
///
/// # Safety
/// `name` a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn EETestUIControlIs(control: *mut c_void, name: *const core::ffi::c_char) -> bool {
    let f = fields(control);
    // SAFETY: a live control's record (found by its C++ pointer); the contract's string
    !f.is_null()
        && unsafe { core::ffi::CStr::from_ptr(name) }.to_bytes() == unsafe { (*f).mControlKind }.class_name().as_bytes()
}

#[cfg(test)]
#[path = "direct_tests.rs"]
mod tests;

/// `combo->ProcessDown()` / `ProcessUp()` (one arrow op: ICF-folded in the original; not virtual since LLE/UI
/// round 10).
#[cfg(not(test))]
pub(crate) fn combo_process_arrow(combo: usize) {
    combo_call(combo as Cpp, EeUiComboCall::ProcessArrow, 0, 0);
}
