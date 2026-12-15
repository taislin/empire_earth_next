//! Trigger tab lifetime and dispatch to the five detail pages.
//! The surrounding form owns the model shared by their iced views.

use core::ffi::c_void;

use crate::screens::editor_tscreen::*;
use crate::screens::editor_tsubs::*;

struct Host<'a>(&'a TriggerPages);

use super::{
    editor_area_ffi::AreaPage,
    editor_object_ffi::ObjectPage,
    editor_subscreens_ffi::{ConditionPage, EffectPage},
    editor_trigger_ffi::TriggerPage,
};

impl TriggerHost for Host<'_> {
    fn set_view(&mut self, editor: usize, enter: bool) {
        super::editor_trigx_ffi::sets_view(editor, enter, &self.0.camera);
    }
    fn entry_names(&mut self, page: i32) -> Vec<String> {
        use ee_sim::scenario::lists::*;
        let list = match page as usize {
            SUB_TRIGGER => NameList::Triggers,
            SUB_CONDITION => NameList::UserConditions,
            SUB_EFFECT => NameList::UserEffects,
            SUB_OBJECT => NameList::UserObjects,
            SUB_AREA => NameList::UserAreas,
            _ => return Vec::new(),
        };
        super::editor_trigx_ffi::display_names(list)
    }

    fn op(&mut self, op: u32, _p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        match op {
            EE_SCREENS_SETS_OP_SCREEN => {
                self.0.route(i[0], i[1], f[0], f[1]);
            }
            EE_SCREENS_SETS_OP_SELECTION => return self.0.pages.selection(i[0], &mut i[1]),
            EE_SCREENS_SETS_OP_SET_SELECTION => self.0.pages.set_selection(i[0], i[1], i[2]),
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
            _ => {}
        }
        0
    }
}

/// All five detail pages live until the last dispatch has returned.
pub(crate) struct TriggerPages {
    camera: std::sync::Arc<ee_sim::world::camera_targets::CameraTargets>,
    // Fields drop in declaration order. The object page releases its selection
    // actions while the area page and the parent tab are still alive.
    trigger: TriggerPage,
    condition: ConditionPage,
    effect: EffectPage,
    object: ObjectPage,
    area: AreaPage,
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
        let (model, owner, session) = crate::screens::editor_form_ffi::building_tab(form as usize);
        let tab = TriggerTab::new(form as usize, index, model.clone());
        let pages = Self {
            camera: session.camera.clone(),
            trigger: TriggerPage::new(index, model.clone()),
            condition: ConditionPage::new(index, model.clone(), owner, session.graphic_effects.clone()),
            effect: EffectPage::new(index, model.clone(), owner, session.graphic_effects.clone()),
            object: ObjectPage::new(index, model.clone(), owner),
            area: AreaPage::new(index, model),
            tab,
            pages: Subs::default(),
        };
        pages.tab.finish();
        pages
    }

    pub(crate) fn sub(&self, k: u32) -> Option<(i32, bool)> {
        Some(self.pages.get(k as i32)?.current())
    }

    pub(crate) fn select(&self, k: u32, selection: i32) {
        if let Some(sub) = self.pages.get(k as i32) {
            sub.set(Some(selection), None);
        }
    }

    pub(crate) fn sub_op(&self, k: u32, what: u32, a: u32, b: u32) -> u32 {
        let Some((selection, _)) = self.sub(k) else { return 0 };
        let args = op_args(k as usize, what, a, b, selection);
        self.dispatch(k as usize, what, args)
    }

    fn dispatch(&self, k: usize, what: u32, (a, b): (u32, u32)) -> u32 {
        match k {
            SUB_TRIGGER => self.trigger.call(what, a, b),
            SUB_CONDITION => self.condition.call(what, a as i32),
            SUB_EFFECT => self.effect.call(what, a as i32),
            SUB_OBJECT => return self.object.call(what, a, b),
            SUB_AREA => self.area.call(what, a as i32, b as i32),
            _ => {}
        }
        0
    }

    fn route(&self, k: i32, slot: i32, x: f32, y: f32) {
        let Some(sub) = self.pages.get(k) else { return };
        let selection = sub.current().0;
        match route(k as usize, slot) {
            Route::None => {}
            Route::MouseMove => match k as usize {
                SUB_OBJECT => self.object.mouse_move(x, y),
                SUB_AREA => self.area.mouse_move(x, y),
                _ => {}
            },
            Route::Call(what, a, b) => {
                self.dispatch(k as usize, what, (arg(a, selection), arg(b, selection)));
            }
        }
    }

    pub(crate) fn sub_call(&self, k: u32, slot: i32, x: f32, y: f32) {
        self.route(k as i32, slot, x, y);
    }

    pub(crate) fn call(&self, what: u32, a: u32, x: f32, y: f32) {
        let t = &self.tab;
        let h = &mut Host(self);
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
