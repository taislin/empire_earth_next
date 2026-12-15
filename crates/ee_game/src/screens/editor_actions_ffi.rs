//! `extern "C"` for the scenario editor's actions (`editor_actions.rs`): the paint actions' records
//! (`EESEAPaintTerrain`, `EESEAPaintElevation`, `EESEAPaintMoutains` hold one each) and the trigger area's rectangle.
//! The world-edit host is `ee_screenscpp_sea` (`Scenario Editor Actions/EESEARust.cpp`), its sequences, the
//! tile's units and the removal composed in `editor_seax.rs`.

use core::ffi::c_void;
use ee_base::math::types::GeRectangle;

use crate::screens::editor_actions::{
    apply_click, apply_lasso, click_execute, lasso_in_rectangle, rotate_selection, PaintRef, SePaintKind, SeaHost,
    SeuHost,
};
use crate::screens::editor_seax;
use crate::screens::editor_seax_ffi::{self, Seax};

struct Host<'a>(Option<&'a ee_sim::world::camera_targets::CameraTargets>);

impl SeaHost for Host<'_> {
    fn op(&mut self, op: u32, i: &mut [i32; 6], f: &mut [f32; 5]) -> i32 {
        if op == super::editor_actions::EE_SCREENS_SEA_STOP_FOLLOW {
            editor_seax::stop_following(&mut Seax(None), self.0.expect("painting a queued area"));
            return 0;
        }
        if let Some(r) = editor_seax::sea(&mut Seax(None), op, i, f) {
            return r;
        }
        editor_seax_ffi::host(None, editor_seax::EE_SCREENS_SEAX_SEA + op, 0, 0, None, i, f) as i32
    }
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<(usize, bool)> {
        editor_seax::tile_units(&mut Seax(None), x, y)
    }
    fn remove_unit(&mut self, unit: usize) {
        editor_seax::remove_unit(&mut Seax(None), unit)
    }
}

/// A paint action's record: the terrain paint (a terrain, b texture), the elevation paint (a the level) or the
/// bulldozer.
pub fn ee_screens_sea_paint_new(kind: u32, a: i32, b: i32) -> PaintRef {
    PaintRef::new(SePaintKind::from_code(kind, a, b))
}

pub fn ee_screens_sea_paint_free(paint: &PaintRef) {
    paint.clear();
}

/// The action's `SetArea`: queues the area when the paint changes anything there; 1 when it queued.
pub fn ee_screens_sea_paint_set_area(paint: &PaintRef, left: i32, top: i32, right: i32, bottom: i32) -> u8 {
    paint.with(|record| u8::from(record.set_area(&mut Host(None), left, top, right, bottom))).unwrap_or(0)
}

/// The action's `Virtual4`: every queued area painted (under the UI copy lock and the world's write lock).
pub fn ee_screens_sea_paint_run(paint: &PaintRef, camera: &ee_sim::world::camera_targets::CameraTargets) {
    paint.with(|record| record.run(&mut Host(Some(camera))));
}

// ---- group 2: the selection's actions (`EESEAMouseClick`, `EESEALasso`, `EESEARotateUnits`, `EESEADeleteUnit`;
// the host `ee_screenscpp_seu` in `Scenario Editor Actions/EESEARust.cpp`, the lasso's pick in `editor_seax.rs`)

/// The selection's host (the deletion, an `EESEARust` kind, runs through it too: `editor_whole_ffi.rs`).
pub(crate) struct Selection;

impl SeuHost for Selection {
    fn op(&mut self, op: u32, unit: usize, a: isize, f: f32) -> usize {
        if let Some(r) = editor_seax::seu(&mut Seax(None), op, unit, a, f) {
            return r;
        }
        let (i, mut f) = ([0i32; 8], [f, 0.0, 0.0, 0.0]);
        let op = editor_seax::EE_SCREENS_SEAX_SEU + op;
        editor_seax_ffi::host(None, op, unit, a as usize, None, &i, &mut f) as usize
    }
    fn pick(&mut self, rectangle: GeRectangle, unit_type: i32) -> Vec<u32> {
        crate::gamecpp::picker::pick_ids(&rectangle, true, core::ptr::null_mut(), unit_type)
    }
}

/// `EESEAMouseClick::Virtual4`: the click's message (an `EEMessage*`, not NULL) applied and released.
pub fn ee_screens_seu_click(message: *mut c_void) {
    apply_click(&mut Selection, message as usize);
}

pub fn ee_screens_seu_click_execute(rotating: bool) -> usize {
    click_execute(&mut Selection, rotating)
}

/// `EESEALasso::Virtual4`: the lasso's message (an `EEMSelectUnits*`) applied over its rectangle and released.
pub fn ee_screens_seu_lasso_message(message: *mut c_void) {
    if message.is_null() {
        return;
    }
    let rectangle = crate::gamecpp::mrecord::rectangle(message as usize);
    apply_lasso(&mut Selection, message as usize, rectangle);
}

/// `EESEALasso::SelectInRectangle`: the selected units in the rectangle deselected, the action
/// (`action`, an `EEAction*`) posted.
pub fn ee_screens_seu_lasso_in_rectangle(action: usize, rectangle: GeRectangle) {
    lasso_in_rectangle(&mut Selection, action, rectangle);
}

/// `EESEARotateUnits::Virtual4`.
pub fn ee_screens_seu_rotate(yaw: f32) {
    rotate_selection(&mut Selection, yaw);
}
