//! `extern "C"` for the scenario editor's object screen whole in Rust (`editor_object.rs`): the object
//! `EESETSObject` holds, made, called and freed by it. The shared control ops (below 100) are
//! `ee_screenscpp_sepl` (`Scenario Editor/EESERBUnitTypes.cpp`), the screen's own `ee_screenscpp_seob`
//! (`Scenario Editor/EESETSObject.cpp`).

use core::ffi::c_void;

use crate::screens::editor_object::selection::{Button, Gesture, Pointer};
use crate::screens::editor_object::*;
use crate::screens::editor_players::SeplHost;
use crate::screens::game_cpp::{Cpp as _, Ffi};

use crate::screens::ui14a_direct::SelectionActions;

struct Host<'a>(&'a SelectionActions);

fn scenario_object(entry: u32) -> Option<ee_sim::ids::ScenarioElementId> {
    crate::screens::editor_trigx_ffi::scenario_element(ee_sim::scenario::lists::EE_SCENARIO_LIST_OBJECTS, entry)
}

impl ObjectHost for Host<'_> {
    fn store_units(&mut self, entry: u32, ids: &[u32]) {
        use ee_sim::world::unit_arrays::VecMember;
        if let Some(id) = scenario_object(entry) {
            ee_sim::scenario::store::with_object_mut(id, |o| o.mUnits.assign(ids));
        }
    }

    fn restore_units(&mut self, entry: u32) {
        // Selection can call back into the scenario. Finish reading its store before selecting live units.
        let Some(id) = scenario_object(entry) else { return };
        let ids = ee_sim::scenario::store::with_object(id, |o| o.mUnits.items.clone()).unwrap_or_default();
        for id in ids {
            let unit = Ffi.world_unit(u64::from(id));
            if unit != 0 {
                crate::screens::editor_calls::sefm_call(
                    crate::screens::editor_form::EE_SCREENS_SEFM_SELECT_UNIT,
                    0,
                    unit,
                    None,
                );
            }
        }
    }

    fn pointer(&self) -> Pointer {
        Pointer {
            view: crate::screens::obj_direct::view_rect(),
            press: if Ffi.mouse_left_just_pressed() {
                Some(Button::Left)
            } else if Ffi.mouse_right_just_pressed() {
                Some(Button::Right)
            } else {
                None
            },
            held: [Ffi.mouse_left_down(), Ffi.mouse_right_down()],
            released: [Ffi.mouse_left_just_unpressed(), Ffi.mouse_right_just_unpressed()],
            double: crate::screens::input_direct::mouse_left_just_double_pressed(),
        }
    }
    fn gesture(&mut self, gesture: Gesture) {
        use crate::screens::ui15a_direct as pick;
        match gesture {
            Gesture::Begin => {
                Ffi.mouse_set_bounds(Ffi.view_left(), Ffi.view_top(), Ffi.view_right(), Ffi.view_bottom());
                return;
            }
            Gesture::Cancel => {}
            Gesture::Click(Button::Left, _) => self.0.add_at_mouse(),
            Gesture::Click(Button::Right, at) => {
                Ffi.uh_point_reset();
                pick::selection_point(at);
                self.0.remove_at(Ffi.uh_point_x(), Ffi.uh_point_y());
            }
            Gesture::Box(Button::Left, rect) => self.0.add_in(rect),
            Gesture::Box(Button::Right, rect) => self.0.remove_in(rect),
            Gesture::SameType => {
                let unit = crate::screens::tk_direct::su_pick();
                if unit != 0 {
                    if Ffi.unit_has_complex(unit) {
                        self.0.add_visible_type(unit);
                    }
                    crate::screens::obj_direct::su_unit_release(unit);
                }
            }
        }
        Ffi.mouse_set_bounds(
            0.,
            0.,
            crate::screens::obj_direct::gb_window_width(),
            crate::screens::obj_direct::gb_window_height(),
        );
    }

    fn unit_sets(&mut self) -> Vec<(u32, Vec<u8>)> {
        use ee_sim::app::unit_sets;
        (0..unit_sets::ee_unit_sets_count())
            .filter(|&id| unit_sets::set_shown(id))
            .map(|id| {
                let mut name = unit_sets::set_name(id).unwrap_or_default();
                if name.last() == Some(&0) {
                    name.pop();
                }
                (id as u32, name)
            })
            .collect()
    }

    fn class_name(&mut self, id: u32) -> Vec<u8> {
        let name = if id == 0 {
            EE_SCREENS_SEOB_IDS_ANY_CLASS
        } else {
            let token = crate::gamecpp::records::world_read();
            ee_sim::world::ClassView::by_index(&token, id as usize)
                .map_or(0, |c| c.unit_class().fields.mNameStringID as u32)
        };
        crate::screens::hud_direct::resource_string(name as i64).unwrap_or_default().to_vec()
    }

    fn scenario_names(&mut self, kind: u32) -> Vec<String> {
        let manager = crate::screens::editor_trigx_ffi::scenario_manager();
        let mut names = Vec::new();
        ee_sim::scenario::entry::ee_scenario_en_list_names(manager, kind, &mut names);
        names.into_iter().map(|name| String::from_utf8_lossy(&name).into_owned()).collect()
    }
}

impl SeplHost for Host<'_> {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 100 {
                if let Some(r) = crate::screens::editor_direct::seob(op, p.map(|x| x as usize), i) {
                    return r;
                }
                if let Some(r) = crate::screens::editor_trigx_ffi::seob(op, p.map(|x| x as usize), i, f) {
                    return r;
                }
                crate::screens::editor_hosts::seobx(op, p.map(|x| x as usize), i, f)
            } else {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
                })
            }
        }
    }
}

/// The object screen (opaque to C++).
pub struct EeScreensSeObject(Object, SelectionActions);

/// Create the object editor and reserve its logical control slots.
/// Freed by `ee_screens_seob_free`.
///
/// # Safety
/// `index` points at the form's next control index.
pub unsafe fn ee_screens_seob_new(form: *mut c_void, index: *mut u32) -> *mut EeScreensSeObject {
    let mut next = unsafe { *index };
    let actions = SelectionActions::new();
    let o = Object::new(
        &mut Host(&actions),
        &mut next,
        crate::screens::editor_form_ffi::building_model(form as usize),
        crate::screens::editor_hosts::font_height(crate::gamecpp::globals::get!(gSeplScreenFont) as _) as f32,
    );
    unsafe { *index = next };
    Box::into_raw(Box::new(EeScreensSeObject(o, actions)))
}

/// Release the selection actions and the object editor.
///
/// # Safety
/// `screen` comes from `ee_screens_seob_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_seob_free(screen: *mut EeScreensSeObject) {
    if screen.is_null() {
        return;
    }
    let b = unsafe { Box::from_raw(screen) };
    b.0.destroy(&mut Host(&b.1));
}

/// One of the screen's members (`EE_SCREENS_SEOB_LOAD` ...) with its arguments; `GetIsSelectOnMap`'s answer.
///
/// # Safety
/// `screen` comes from `ee_screens_seob_new` (or is NULL).
pub unsafe fn ee_screens_seob_call(screen: *const EeScreensSeObject, what: u32, a: u32, b: u32) -> u32 {
    if screen.is_null() {
        return 0;
    }
    // shared: a host call can come back into the screen (a mode radio's event refreshes it)
    let EeScreensSeObject(o, actions) = unsafe { &*screen };
    let h = &mut Host(actions);
    match what {
        EE_SCREENS_SEOB_CLEAR_UNIT_LIST => o.clear_unit_list(),
        EE_SCREENS_SEOB_DEACTIVATE => o.deactivate(h),
        EE_SCREENS_SEOB_LIST_OP => o.list_op(h, a as i32, b),
        EE_SCREENS_SEOB_ACTIVATE => o.activate(h),
        EE_SCREENS_SEOB_STORE => o.store(h, a),
        EE_SCREENS_SEOB_LOAD => o.load(h, a, |mode| {
            crate::screens::scenario_editor_ffi::select_object_mode(
                crate::screens::ui_objects::editor_form() as usize,
                mode,
            )
        }),
        EE_SCREENS_SEOB_UPDATE_SELECTION => o.update_selection(h, a),
        EE_SCREENS_SEOB_IS_SELECT_ON_MAP => return o.is_select_on_map() as u32,
        EE_SCREENS_SEOB_SET_SELECT_ON_MAP => {
            o.cancel_selection(h);
            o.set_mode(if a != 0 { ObjectMode::Map } else { ObjectMode::Specification })
        }
        EE_SCREENS_SEOB_CLEAR_UNIT_IDS => o.clear_unit_ids(),
        _ => {}
    }
    0
}

/// `MouseMove` at (x, y).
///
/// # Safety
/// `screen` comes from `ee_screens_seob_new` (or is NULL).
pub unsafe fn ee_screens_seob_mouse_move(screen: *const EeScreensSeObject, x: f32, y: f32) {
    if !screen.is_null() {
        let EeScreensSeObject(o, actions) = unsafe { &*screen };
        o.mouse_move(&mut Host(actions), x, y);
    }
}
