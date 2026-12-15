//! A shortcut retains its own arena IDs through selection and any callbacks.

use crate::screens::hot_keys::{self, EeScreensHotKeyUnit, HotKeyHost, IdleUnit};
use crate::screens::menus_ffi::Form;
use ee_sim::{ids::UnitId, world::camera_targets::CameraTargets};

struct Shortcut<'a> {
    owner: &'a crate::sim_world::WorldCell,
    host: &'a mut Form,
    camera: &'a CameraTargets,
    complexes: Vec<Option<UnitId>>,
}

/// One of the hot key events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    if !hot_keys::is_hot_key_event(event) {
        return None;
    }
    let Some(manager) = super::ui_objects::manager() else { return Some(0) };
    let mut shortcut = Shortcut { owner: manager.owner, host, camera: &manager.session.camera, complexes: Vec::new() };
    hot_keys::dispatch(&mut shortcut, event)
}

pub(crate) fn select_idle(owner: &crate::sim_world::WorldCell, unit: IdleUnit, shift: bool, camera: &CameraTargets) {
    let mut host = Form::model();
    unit.select(&mut Shortcut { owner, host: &mut host, camera, complexes: Vec::new() }, shift);
}

impl HotKeyHost for Shortcut<'_> {
    fn call(&mut self, op: u32, a: u32, b: u32, c: u32) -> u32 {
        self.host.op(op, a, b, c, 0)
    }
    fn units(&mut self, aircraft: bool) -> Vec<EeScreensHotKeyUnit> {
        let begun = crate::screens::sgvw::begin();
        let target =
            if aircraft { super::screens_more_calls::hot_key_target(&mut super::game_cpp::Ffi) } else { [0.; 2] };
        let out = super::hud_views::hot_key_units(aircraft, target, &mut self.complexes);
        if let Some(g) = begun {
            crate::screens::sgvw::record(g, &format!("HK {} {out:?}", aircraft as u32));
        }
        out
    }
    fn center(&mut self, index: usize) {
        // Read the position after the selection callback. A stale generation
        // resolves to the original zero location, never to a replacement unit.
        use crate::gamecpp::records::{read_unit_in, UnitKey};
        let owner = self.owner;
        let at = self
            .complexes
            .get(index)
            .copied()
            .flatten()
            .and_then(|id| {
                read_unit_in(owner, UnitKey::Id(id), |_, unit| {
                    let m = unit.physical_model.location.m;
                    Some([m[0][3], m[1][3], m[2][3]])
                })
            })
            .unwrap_or_default();
        super::game_calls_more::center(&mut super::game_cpp::Ffi, self.camera, at);
    }
}
