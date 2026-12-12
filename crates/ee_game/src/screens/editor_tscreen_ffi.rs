//! Trigger tab lifetime and dispatch to the five detail pages.
//! The surrounding form owns the model shared by their iced views.

use core::ffi::c_void;

use crate::screens::editor_tscreen::*;
use crate::screens::editor_tsubs::*;

struct Host<'a>(&'a Subs);

/// The sub-screens' FFI objects (`editor_area_ffi.rs`, `editor_object_ffi.rs`, `editor_subscreens_ffi.rs`,
/// `editor_trigger_ffi.rs`).
mod subs {
    pub use crate::screens::editor_area_ffi::*;
    pub use crate::screens::editor_object_ffi::*;
    pub use crate::screens::editor_subscreens_ffi::*;
    pub use crate::screens::editor_trigger_ffi::*;
}

/// The sub-screen `k`'s slot `slot` (`EE_SCREENS_SETS_SCREEN_*`; `MouseMove` at `x`, `y`), as its class forwarded it.
///
/// # Safety
/// `s` is the tab's live record: its objects are the sub-screens' FFI boxes.
unsafe fn sub_call(s: &Subs, k: i32, slot: i32, x: f32, y: f32) {
    let Some(sub) = s.get(k) else { return };
    let obj = sub.obj;
    if obj == 0 {
        return;
    }
    let selection = sub.current().0;
    match route(k as usize, slot) {
        Route::None => {}
        Route::MouseMove => match k as usize {
            SUB_OBJECT => unsafe { subs::ee_screens_seob_mouse_move(obj as *const _, x, y) },
            _ => unsafe { subs::ee_screens_sear_mouse_move(obj as *const _, x, y) },
        },
        Route::Call(what, a, b) => {
            let (a, b) = (arg(a, selection), arg(b, selection));
            unsafe {
                match k as usize {
                    SUB_TRIGGER => subs::ee_screens_setr_call(obj as *const _, what, a, b),
                    SUB_CONDITION => subs::ee_screens_secd_call(obj as *const _, what, a as i32),
                    SUB_EFFECT => subs::ee_screens_sefx_call(obj as *const _, what, a as i32),
                    SUB_OBJECT => {
                        subs::ee_screens_seob_call(obj as *const _, what, a, b);
                    }
                    _ => subs::ee_screens_sear_call(obj as *const _, what, a as i32, b as i32),
                }
            }
        }
    }
}

impl TriggerHost for Host<'_> {
    fn entry_names(&mut self, page: i32) -> Vec<String> {
        use ee_sim::scenario::lists::*;
        let list = match page as usize {
            SUB_TRIGGER => EE_SCENARIO_NAMES_TRIGGERS,
            SUB_CONDITION => EE_SCENARIO_NAMES_USER_CONDITIONS,
            SUB_EFFECT => EE_SCENARIO_NAMES_USER_EFFECTS,
            SUB_OBJECT => EE_SCENARIO_NAMES_USER_OBJECTS,
            SUB_AREA => EE_SCENARIO_NAMES_USER_AREAS,
            _ => return Vec::new(),
        };
        let mut names = Vec::new();
        let manager = crate::screens::editor_trigx_ffi::scenario_manager();
        ee_sim::scenario::entry::ee_scenario_en_list_names(manager, list, &mut names);
        names.into_iter().map(|name| String::from_utf8_lossy(&name).into_owned()).collect()
    }

    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        match op {
            EE_SCREENS_SETS_OP_SCREEN => {
                // SAFETY: this host borrows the owning tab for the whole callback.
                unsafe { sub_call(self.0, i[0], i[1], f[0], f[1]) };
            }
            EE_SCREENS_SETS_OP_SELECTION => return self.0.selection(i[0], &mut i[1]),
            EE_SCREENS_SETS_OP_SET_SELECTION => self.0.set_selection(i[0], i[1], i[2]),
            EE_SCREENS_SETS_OP_REDRAW => crate::screens::editor_hosts::redraw_all(),
            EE_SCREENS_SETS_OP_STORING => {
                crate::gamecpp::globals::set!(gB4C3220, i[0] != 0);
            }
            EE_SCREENS_SETS_OP_DEBUG_IDS => {
                return ee_sim::ids::ScenarioManagerId::from_raw(
                    crate::gamecpp::records::g_fields().mScenarioManager as usize as u64,
                )
                .and_then(|mid| ee_sim::scenario::store::with_manager(mid, |mgr| mgr.fields.mShowDebugIDs as i32))
                .unwrap_or(0);
            }
            _ => return crate::screens::editor_trigx_ffi::sets(op, p, i, f).unwrap_or(0),
        }
        0
    }
}

/// All five detail pages live until the last dispatch has returned.
pub(crate) struct TriggerPages {
    tab: TriggerTab,
    pages: Subs,
}

/// The tab's members: `AlphaSort`, `SelectEntry`, `Leave`, `Update`, `DecPriority`, `DeleteEntry`,
/// `DuplicateEntry`, `ShowTab(a: the button's id)`, `StoreEntry`, `Disable`, `HideText`, `ShowText`,
/// `HideAlphaSort`, `ShowAlphaSort`, `ShowSelection`, `IncPriority`, `NewEntry`, `Enter`,
/// `SelectName`, `FillList`, `Enable`, `UpdateKeys`, `MouseMove(x, y)`, `RefreshScreen`, `Draw(p: the rectangle)`;
/// choosing an entry by row.
pub const EE_SCREENS_SETS_ALPHA_SORT: u32 = 1;
pub const EE_SCREENS_SETS_SELECT_ENTRY: u32 = 2;
pub const EE_SCREENS_SETS_LEAVE: u32 = 3;
pub const EE_SCREENS_SETS_UPDATE: u32 = 4;
pub const EE_SCREENS_SETS_DEC_PRIORITY: u32 = 5;
pub const EE_SCREENS_SETS_DELETE_ENTRY: u32 = 6;
pub const EE_SCREENS_SETS_DUPLICATE_ENTRY: u32 = 7;
pub const EE_SCREENS_SETS_SHOW_TAB: u32 = 8;
pub const EE_SCREENS_SETS_STORE_ENTRY: u32 = 9;
pub const EE_SCREENS_SETS_DISABLE: u32 = 10;
pub const EE_SCREENS_SETS_HIDE_TEXT: u32 = 11;
pub const EE_SCREENS_SETS_SHOW_TEXT: u32 = 12;
pub const EE_SCREENS_SETS_HIDE_ALPHA_SORT: u32 = 13;
pub const EE_SCREENS_SETS_SHOW_ALPHA_SORT: u32 = 14;
pub const EE_SCREENS_SETS_SHOW_SELECTION: u32 = 15;
pub const EE_SCREENS_SETS_INC_PRIORITY: u32 = 16;
pub const EE_SCREENS_SETS_NEW_ENTRY: u32 = 18;
pub const EE_SCREENS_SETS_ENTER: u32 = 19;
pub const EE_SCREENS_SETS_SELECT_NAME: u32 = 20;
pub const EE_SCREENS_SETS_FILL_LIST: u32 = 21;
pub const EE_SCREENS_SETS_ENABLE: u32 = 22;
pub const EE_SCREENS_SETS_UPDATE_KEYS: u32 = 23;
pub const EE_SCREENS_SETS_MOUSE_MOVE: u32 = 24;
pub const EE_SCREENS_SETS_REFRESH_SCREEN: u32 = 25;
pub const EE_SCREENS_SETS_CHOOSE_ENTRY: u32 = 30;

impl TriggerPages {
    /// Reserve the logical slots and create the pages in the original order.
    pub(crate) fn new(form: *mut c_void, index: &mut u32) -> Self {
        let model = crate::screens::editor_form_ffi::building_model(form as usize);
        let tab = TriggerTab::new(form as usize, index, model);
        let mut pages = Subs::default();
        // SAFETY: the group supplies the live form and its current index.
        unsafe {
            let made: [usize; SUB_COUNT] = [
                subs::ee_screens_setr_new(form, index) as usize,
                subs::ee_screens_secd_new(form, index) as usize,
                subs::ee_screens_sefx_new(form, index) as usize,
                subs::ee_screens_seob_new(form, index) as usize,
                subs::ee_screens_sear_new(form, index) as usize,
            ];
            for (sub, obj) in pages.0.iter_mut().zip(made) {
                sub.obj = obj;
            }
        }
        tab.finish();
        Self { tab, pages }
    }

    /// The replay driver reads the object and the selection in the same snapshot.
    pub(crate) fn sub(&self, k: u32) -> Option<(usize, i32, bool)> {
        let sub = self.pages.get(k as i32)?;
        let (index, valid) = sub.current();
        Some((sub.obj, index, valid))
    }

    pub(crate) fn select(&self, k: u32, selection: i32) {
        if let Some(sub) = self.pages.get(k as i32) {
            sub.set(Some(selection), None);
        }
    }

    pub(crate) fn sub_op(&self, k: u32, what: u32, a: u32, b: u32) -> u32 {
        let Some(sub) = self.pages.get(k as i32) else { return 0 };
        let obj = sub.obj;
        if obj == 0 {
            return 0;
        }
        let (a, b) = op_args(k as usize, what, a, b, sub.current().0);
        // SAFETY: the owning tab retains each page until dispatch returns.
        unsafe {
            match k as usize {
                SUB_TRIGGER => subs::ee_screens_setr_call(obj as *const _, what, a, b),
                SUB_CONDITION => subs::ee_screens_secd_call(obj as *const _, what, a as i32),
                SUB_EFFECT => subs::ee_screens_sefx_call(obj as *const _, what, a as i32),
                SUB_OBJECT => return subs::ee_screens_seob_call(obj as *const _, what, a, b),
                _ => subs::ee_screens_sear_call(obj as *const _, what, a as i32, b as i32),
            }
        }
        0
    }

    pub(crate) fn sub_call(&self, k: u32, slot: i32, x: f32, y: f32) {
        // SAFETY: this borrow keeps all page objects live.
        unsafe {
            sub_call(&self.pages, k as i32, slot, x, y);
        }
    }

    pub(crate) fn call(&self, what: u32, a: u32, x: f32, y: f32) {
        let t = &self.tab;
        let h = &mut Host(&self.pages);
        match what {
            EE_SCREENS_SETS_ALPHA_SORT => t.alpha_sort(h),
            EE_SCREENS_SETS_SELECT_ENTRY => t.select_entry(h),
            EE_SCREENS_SETS_LEAVE => t.leave(h),
            EE_SCREENS_SETS_UPDATE => t.update(h),
            EE_SCREENS_SETS_DEC_PRIORITY => t.dec_priority(h),
            EE_SCREENS_SETS_DELETE_ENTRY => t.delete_entry(h),
            EE_SCREENS_SETS_DUPLICATE_ENTRY => t.duplicate_entry(h),
            EE_SCREENS_SETS_SHOW_TAB => t.show_tab(h, a),
            EE_SCREENS_SETS_STORE_ENTRY => t.store_entry(h),
            EE_SCREENS_SETS_DISABLE => t.disable(h),
            EE_SCREENS_SETS_HIDE_TEXT => t.show_text(false),
            EE_SCREENS_SETS_SHOW_TEXT => t.show_text(true),
            EE_SCREENS_SETS_HIDE_ALPHA_SORT => t.show_alpha_sort(false),
            EE_SCREENS_SETS_SHOW_ALPHA_SORT => t.show_alpha_sort(true),
            EE_SCREENS_SETS_SHOW_SELECTION => t.show_selection(h),
            EE_SCREENS_SETS_INC_PRIORITY => t.inc_priority(h),
            EE_SCREENS_SETS_NEW_ENTRY => t.new_entry(h),
            EE_SCREENS_SETS_ENTER => t.enter(h),
            EE_SCREENS_SETS_SELECT_NAME => t.select_name(h),
            EE_SCREENS_SETS_FILL_LIST => t.fill_list(h),
            EE_SCREENS_SETS_ENABLE => t.enable(h),
            EE_SCREENS_SETS_UPDATE_KEYS => {
                t.when_selected(h, crate::screens::editor_tscreen::EE_SCREENS_SETS_SCREEN_UPDATE_KEYS, 0.0, 0.0)
            }
            EE_SCREENS_SETS_MOUSE_MOVE => {
                t.when_selected(h, crate::screens::editor_tscreen::EE_SCREENS_SETS_SCREEN_MOUSE_MOVE, x, y)
            }
            EE_SCREENS_SETS_REFRESH_SCREEN => {
                t.when_selected(h, crate::screens::editor_tscreen::EE_SCREENS_SETS_SCREEN_REFRESH, 0.0, 0.0)
            }
            EE_SCREENS_SETS_CHOOSE_ENTRY => t.choose_entry(h, a),
            _ => {}
        }
    }
}

impl Drop for TriggerPages {
    fn drop(&mut self) {
        for (k, sub) in self.pages.0.iter_mut().enumerate() {
            let obj = std::mem::take(&mut sub.obj);
            // SAFETY: each page is released once, in construction order.
            unsafe {
                match k {
                    SUB_TRIGGER => subs::ee_screens_setr_free(obj as *mut _),
                    SUB_CONDITION => subs::ee_screens_secd_free(obj as *mut _),
                    SUB_EFFECT => subs::ee_screens_sefx_free(obj as *mut _),
                    SUB_OBJECT => subs::ee_screens_seob_free(obj as *mut _),
                    _ => subs::ee_screens_sear_free(obj as *mut _),
                }
            }
        }
    }
}
