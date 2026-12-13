//! Trigger object selection dispatches a separate action per gesture.
use super::editor_form::SharedEditorModel;

use crate::screens::editor_object::selection::{Button, Gesture, Pointer};
use crate::screens::editor_object::*;
use crate::screens::editor_players::SeplHost;
use crate::screens::game_cpp::{Cpp as _, Ffi};

use crate::screens::ui14a_direct;

struct Host;

fn scenario_object(entry: u32) -> Option<ee_sim::ids::ScenarioElementId> {
    crate::screens::editor_trigx_ffi::scenario_element(ee_sim::scenario::lists::EE_SCENARIO_LIST_OBJECTS, entry)
}

impl ObjectHost for Host {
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
            Gesture::Click(Button::Left, _) | Gesture::Box(..) => ui14a_direct::trigger_selection(gesture),
            Gesture::Click(Button::Right, at) => {
                Ffi.uh_point_reset();
                pick::selection_point(at);
                ui14a_direct::trigger_remove(Ffi.uh_point_x(), Ffi.uh_point_y());
            }
            Gesture::SameType => {
                let unit = crate::screens::tk_direct::su_pick();
                if unit != 0 {
                    if Ffi.unit_has_complex(unit) {
                        ui14a_direct::trigger_add_visible_type(unit);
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
        ee_sim::app::unit_sets::editor_sets()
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

impl SeplHost for Host {
    fn op(&mut self, op: u32, args: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        self.trigger(op, &mut crate::screens::editor_trigx::Statement { args, ..Default::default() }, i, f)
    }

    fn trigger(
        &mut self,
        op: u32,
        call: &mut crate::screens::editor_trigx::Statement<'_>,
        i: &mut [i32; 4],
        f: &mut [f32; 4],
    ) -> i32 {
        if op >= 100 {
            if let Some(r) = crate::screens::editor_direct::seob(op, call, i) {
                return r;
            }
            if let Some(r) = crate::screens::editor_trigx_ffi::seob(op, call, i, f) {
                return r;
            }
            crate::screens::editor_hosts::seobx(op, call.args, i, f)
        } else {
            crate::screens::editor_world::host(op, i, f, |i, f| {
                crate::screens::editor_direct::sepl(op, call.args, i, f)
            })
        }
    }
}

pub(super) struct ObjectPage(Object);
impl ObjectPage {
    pub(super) fn new(index: &mut u32, model: SharedEditorModel) -> Self {
        let object = Object::new(&mut Host, index, model, crate::gamecpp::startup::editor_font_height());
        Self(object)
    }
    pub(super) fn call(&self, what: u32, a: u32, b: u32) -> u32 {
        let Self(o) = self;
        let h = &mut Host;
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

    pub(super) fn mouse_move(&self, x: f32, y: f32) {
        self.0.mouse_move(&mut Host, x, y);
    }
}
impl Drop for ObjectPage {
    fn drop(&mut self) {
        self.0.destroy(&mut Host);
    }
}
