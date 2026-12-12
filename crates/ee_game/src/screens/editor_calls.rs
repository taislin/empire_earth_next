//! Editor tab and action adapters for the statement hosts. Unit tests use
//! inert adapters while checking the surrounding sequence of statements.

#![allow(clippy::too_many_arguments)]

pub(crate) use real::*;

use crate::screens::editor_players::{Players, SeplHost};

/// Take a shared reference to the Players tab before invoking the host. A page
/// change may immediately read this tab again while populating a tech list.
pub(crate) fn with_players<T: Default>(group: usize, run: impl FnOnce(&Players, &mut dyn SeplHost) -> T) -> T {
    #[cfg(not(test))]
    if let Some(tab) = crate::screens::editor_groups_ffi::players_tab(group) {
        return run(&tab, &mut crate::screens::editor_players_ffi::Host);
    }
    #[cfg(test)]
    let _ = (group, run);
    T::default()
}

#[cfg(not(test))]
mod real {
    use core::ffi::c_void;

    use crate::screens::{editor_form_ffi, editor_groups_ffi, editor_tscreen_ffi, editor_unit_ffi, editor_whole_ffi};

    pub use editor_tscreen_ffi::{
        EE_SCREENS_SETS_ALPHA_SORT, EE_SCREENS_SETS_DEC_PRIORITY, EE_SCREENS_SETS_DELETE_ENTRY,
        EE_SCREENS_SETS_DUPLICATE_ENTRY, EE_SCREENS_SETS_INC_PRIORITY, EE_SCREENS_SETS_NEW_ENTRY,
        EE_SCREENS_SETS_SELECT_ENTRY, EE_SCREENS_SETS_SELECT_NAME, EE_SCREENS_SETS_SHOW_TAB,
    };
    pub use editor_unit_ffi::{
        EE_SCREENS_SEUN_REFRESH, EE_SCREENS_SEUN_RESELECT, EE_SCREENS_SEUN_SHOW_CARGO, EE_SCREENS_SEUN_SHOW_UNIT,
    };

    // SAFETY (every entry below): the handles are the live objects (or NULL) the caller names
    pub fn segr_tab(g: usize) -> usize {
        editor_groups_ffi::initialized(g)
    }
    pub fn segr_call(g: usize, slot: i32, x: f32, y: f32) {
        editor_groups_ffi::dispatch(g, slot, x, y)
    }
    pub fn seun_call(tab: usize, what: u32, a: i32, p: usize) {
        if let Some(event) = editor_unit_ffi::UnitEvent::decode(what, a != 0, [0.; 2], p) {
            editor_unit_ffi::send_unit_event(tab, event);
        }
    }
    pub(crate) use editor_form_ffi::{exit_after_save, sefm_call, tab_group};
    pub fn sefm_selected_count() -> u32 {
        editor_form_ffi::selected_unit_count()
    }
    pub fn sets_call(tab: usize, what: u32, a: u32) {
        if let Some(tab) = editor_groups_ffi::trigger_tab(tab) {
            tab.call(what, a, 0., 0.);
        }
    }
    pub fn sets_sub_op(tab: usize, k: u32, what: u32, a: u32, b: u32) -> u32 {
        editor_groups_ffi::trigger_tab(tab).map_or(0, |tab| tab.sub_op(k, what, a, b))
    }
    pub fn area_center() -> Option<[f32; 2]> {
        editor_form_ffi::editor_snapshot().trigger_area.center()
    }
    pub fn see_viewport(event: usize, rectangle: &[f32; 4], hidden: bool) {
        if let Some(ev) = editor_whole_ffi::see_from_ui_event(event as *mut c_void) {
            unsafe { editor_whole_ffi::ee_screens_see_viewport(&ev, rectangle.as_ptr(), hidden as u8) };
        }
    }
}

#[cfg(test)]
mod real {
    // (the FFI modules' numbers, which the tests do not build)
    pub(crate) const EE_SCREENS_SETS_ALPHA_SORT: u32 = 1;
    pub(crate) const EE_SCREENS_SETS_SELECT_ENTRY: u32 = 2;
    pub(crate) const EE_SCREENS_SETS_DEC_PRIORITY: u32 = 5;
    pub(crate) const EE_SCREENS_SETS_DELETE_ENTRY: u32 = 6;
    pub(crate) const EE_SCREENS_SETS_DUPLICATE_ENTRY: u32 = 7;
    pub(crate) const EE_SCREENS_SETS_INC_PRIORITY: u32 = 16;
    pub(crate) const EE_SCREENS_SETS_NEW_ENTRY: u32 = 18;
    pub(crate) const EE_SCREENS_SETS_SELECT_NAME: u32 = 20;
    pub(crate) const EE_SCREENS_SEUN_RESELECT: u32 = 9;
    pub(crate) const EE_SCREENS_SEUN_SHOW_CARGO: u32 = 13;
    pub(crate) const EE_SCREENS_SEUN_SHOW_UNIT: u32 = 15;

    pub(crate) fn segr_tab(_: usize) -> usize {
        0
    }
    pub(crate) fn segr_call(_: usize, _: i32, _: f32, _: f32) {}
    pub(crate) fn seun_call(_: usize, _: u32, _: i32, _: usize) {}
    pub(crate) fn tab_group(_: usize, _: u32) -> usize {
        0
    }
    pub(crate) fn exit_after_save() {}
    pub(crate) fn sefm_call(_: u32, _: i32, _: usize, _: Option<&[f32; 4]>) -> i32 {
        0
    }
    pub(crate) fn sefm_selected_count() -> u32 {
        0
    }
    pub(crate) fn sets_call(_: usize, _: u32, _: u32) {}
    pub(crate) fn sets_sub_op(_: usize, _: u32, _: u32, _: u32, _: u32) -> u32 {
        0
    }
    pub(crate) fn area_center() -> Option<[f32; 2]> {
        None
    }

    pub(crate) fn see_viewport(_: usize, _: &[f32; 4], _: bool) {}
}
