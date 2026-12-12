//! `extern "C"` for the scenario editor's actions whole in Rust (`editor_whole.rs`): the record an `EESEARust`
//! (`ee/EESEARust.h`) holds, made, begun, run and freed by it, and the calls of the actions' users (the rotation,
//! the trigger area's corner, the wall and gate placements). The host is `ee_screenscpp_sew` (`Scenario Editor
//! Actions/EESEARust.cpp`), its sequences composed in `editor_seax.rs`.

use core::ffi::c_void;

use std::sync::{Arc, Mutex};

use ee_base::math::types::GeTransformation;

use crate::screens::editor_events::{SeeHost, SeeKind};
use crate::screens::editor_place::{SepHost, EE_SCREENS_SEP_PARTS};
use crate::screens::editor_seax;
use crate::screens::editor_seax_ffi::Seax;
use crate::screens::editor_whole::{
    SewAction, SewActionRef, SewElevation, SewGate, SewHost, SewWall, EE_SCREENS_SEW_OP_RANDOM_MAP,
    EE_SCREENS_SEW_OP_TEXT_FREE, EE_SCREENS_SEW_OP_TEXT_RUN,
};

struct Host;

impl SepHost for Host {
    fn sep(&mut self, op: u32, p: usize, t: &mut GeTransformation, i: &mut [i32; 8], f: &mut [f32; 4]) -> i32 {
        if op == EE_SCREENS_SEP_PARTS {
            // p: room for i1 ids (and one for a simple unit)
            let out = unsafe { core::slice::from_raw_parts_mut(p as *mut i32, i[1].max(1) as usize) };
            return editor_seax::parts(&mut Seax, i[0], i[1], out);
        }
        if let Some(r) = editor_seax::sep(&mut Seax, op, t, i, f) {
            return r;
        }
        // a transformation is sixteen floats, row by row (GETransformation's mMatrix)
        let t = t.m.as_mut_ptr().cast::<f32>();
        let (op, null) = (editor_seax::EE_SCREENS_SEAX_SEP + op, core::ptr::null_mut());
        unsafe {
            crate::screens::editor_seax_ffi::host(op, p as *mut c_void, null, t, i.as_mut_ptr(), f.as_mut_ptr()) as i32
        }
    }
}

impl SewHost for Host {
    fn op(&mut self, op: u32, p: usize, i: &mut [i32; 8], f: &mut [f32; 4]) -> i32 {
        if op == EE_SCREENS_SEW_OP_RANDOM_MAP {
            // p: the i0 players' indices
            let players = unsafe { core::slice::from_raw_parts(p as *const i32, i[0].max(0) as usize) };
            let at = editor_seax::random_map(&mut Seax, players, i[1], i[2], i[3], i[4]);
            f[..3].copy_from_slice(&at);
            return 0;
        }
        if op == EE_SCREENS_SEW_OP_TEXT_RUN {
            crate::screens::editor_selt_ffi::ee_screens_seia_run(p as *mut c_void, i[0] != 0);
            return 0;
        }
        if op == EE_SCREENS_SEW_OP_TEXT_FREE {
            crate::screens::editor_selt_ffi::seia_info_free(p as *mut c_void);
            return 0;
        }
        if let Some(r) = editor_seax::sew(&mut Seax, op, p, i, f) {
            return r;
        }
        let (op, null) = (editor_seax::EE_SCREENS_SEAX_SEW + op, core::ptr::null_mut());
        unsafe {
            crate::screens::editor_seax_ffi::host(
                op,
                p as *mut c_void,
                null,
                core::ptr::null_mut(),
                i.as_mut_ptr(),
                f.as_mut_ptr(),
            ) as i32
        }
    }
    fn delete(&mut self, what: crate::screens::editor_actions::SeuDelete) {
        crate::screens::editor_actions::delete_units(&mut crate::screens::editor_actions_ffi::Selection, what);
    }
    fn elevation(&mut self) -> Option<SewElevation> {
        editor_seax::elevation(&mut Seax, crate::screens::editor_map_ffi::elevation_input())
    }
}

/// The action of `kind` (`EE_SCREENS_SEW_*`) for the `EESEARust` `owner`, with its object and arguments; `None` for
/// an unknown kind.
pub fn ee_screens_sew_new(
    owner: *mut c_void,
    kind: u32,
    object: *mut c_void,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
) -> Option<SewActionRef> {
    SewAction::new(&mut Host, owner as usize, kind, object as usize, a, b, c, d).map(SewActionRef::from_action)
}

/// After the `EESEARust` holds it: the kinds made posted post.
pub fn ee_screens_sew_begin(action: &SewActionRef) {
    action.with(|a| a.begin(&mut Host));
}

/// `Virtual4`.
pub fn ee_screens_sew_run(action: &SewActionRef) {
    action.with(|a| a.run(&mut Host));
}

/// The `EESEARust`'s destructor.
pub fn ee_screens_sew_free(action: &SewActionRef) {
    if let Some(action) = action.take() {
        action.free(&mut Host);
    }
}

/// The rotation's yaw kept and the action posted (`EESEARotateUnits::Rotate`).
pub fn ee_screens_sew_rotate(action: &SewActionRef, yaw: f32) {
    action.with(|a| a.rotate(&mut Host, yaw));
}

/// The trigger area's dragged corner (`EESEAPaintArea::SetCorner`).
pub fn ee_screens_sew_area_corner(action: &SewActionRef, x: i32, y: i32) {
    action.with(|a| a.area_corner(&mut Host, x, y));
}

/// `EESEAPlaceWall::Place`: a wall line queued and the action posted.
pub fn ee_screens_sew_wall(action: &SewActionRef, x0: f32, y0: f32, x1: f32, y1: f32, player: i32, technology: i32) {
    let wall = SewWall { start: (x0, y0), end: (x1, y1), player, technology };
    action.with(|a| a.place_wall(&mut Host, wall));
}

/// `EESEAPlaceGate::Place`: a gate queued and the action posted when every ghost can be placed; 1 when it was.
pub fn ee_screens_sew_gate(action: &SewActionRef, x: i32, y: i32, player: i32, technology: i32, direction: i32) -> u8 {
    let gate = SewGate { x, y, player, technology, direction };
    action.with(|a| u8::from(a.place_gate(&mut Host, gate))).unwrap_or(0)
}

/// `EESEAPlaceUnit::Place(player)`: 1 when any unit was queued (the action posted).
pub fn ee_screens_sew_place_unit(action: &SewActionRef, player: i32) -> u8 {
    action.with(|a| u8::from(a.place_unit(&mut Host, player))).unwrap_or(0)
}

/// `EESEAMoveUnit::PickUp(id)`.
pub fn ee_screens_sew_pick_up(action: &SewActionRef, id: u32) {
    action.with(|a| a.pick_up(&mut Host, id));
}

/// `EESEAMoveUnit::PutDown`.
pub fn ee_screens_sew_put_down(action: &SewActionRef) {
    action.with(|a| a.put_down(&mut Host));
}

/// `EESEAMoveUnit::Cancel`.
pub fn ee_screens_sew_cancel(action: &SewActionRef) {
    action.with(|a| a.cancel(&mut Host));
}

/// The move's `mIsMoving`: 1 while a unit is picked up.
pub fn ee_screens_sew_moving(action: &SewActionRef) -> u8 {
    u8::from(action.with_ref(|a| a.moving()).unwrap_or(false))
}

/// A unit queued for the placement without a ghost (the original's `mUnits.push_back`: no transport, not posted);
/// `t` the unit's transformation (sixteen floats).
///
/// # Safety
/// `t` points at sixteen floats.
pub unsafe fn ee_screens_sew_place_push(
    action: &SewActionRef,
    player: i32,
    unit_type: i32,
    t: *const f32,
    animation: i32,
) {
    let mut transformation = GeTransformation::IDENTITY;
    let floats = unsafe { core::slice::from_raw_parts(t, 16) };
    for (k, v) in floats.iter().enumerate() {
        transformation.m[k / 4][k % 4] = *v;
    }
    let entry =
        crate::screens::editor_place::SepPlaced { container: -1, t: transformation, player, unit_type, animation };
    action.with(|a| a.place_push(entry));
}

// ---- the editor form's events whole in Rust (`editor_events.rs`; `EESEERust`; the host `ee_screenscpp_see` in
// `EEUIFSETRBPaintType.cpp`)

pub(crate) fn quick_file(owner: usize, save: bool) {
    let event = if save { SeeKind::QuickSave { owner } } else { SeeKind::QuickLoad { owner } };
    event.process(&mut Host, 0);
}

pub(crate) fn post_viewport(mut rect: [f32; 4], show: bool) {
    SeeHost::op(
        &mut Host,
        crate::screens::editor_events::EE_SCREENS_SEE_OP_POST_VIEWPORT,
        [0; 3],
        &mut [i32::from(show), 0, 0, 0],
        &mut rect,
    );
}

impl SeeHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        use crate::screens::editor_tabsx as tabsx;
        if let Some(r) = tabsx::see(&mut crate::screens::editor_sefmx::cpp, &mut tabsx::seex, op, p, i, f) {
            return r;
        }
        use crate::screens::editor_events as ev;
        let statement = match op {
            ev::EE_SCREENS_SEE_OP_HAS_EDITOR => ev::EE_SCREENS_SEEX_HAS_EDITOR,
            _ => return 0,
        };
        tabsx::seex(statement, p, i, f)
    }
}

pub use crate::screens::editor_events::SeeEventRef;

/// Extracts the [`SeeEventRef`] stored on a `UIEvent*` (NULL-safe).
pub fn see_from_ui_event(ui_event: *mut c_void) -> Option<SeeEventRef> {
    if ui_event.is_null() {
        return None;
    }
    crate::gamecpp::records::ui_event(ui_event as usize)
        .handler::<crate::screens::cpp_events::ScenarioEvent>()?
        .0
        .clone()
}

/// The event of `kind` (`EE_SCREENS_SEE_*`; `object` the quick save/load action); `None` for an unknown kind.
pub fn ee_screens_see_new(kind: u32, object: *mut c_void) -> Option<SeeEventRef> {
    SeeKind::new(&mut Host, kind, object as usize).map(|e| Arc::new(Mutex::new(Some(e))))
}

/// `ProcessEvent`: the event’s control `entity`.
pub fn ee_screens_see_process(event: &SeeEventRef, entity: *mut c_void) -> i32 {
    let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return 0;
    };
    if e == SeeKind::SaveTriggersOnly {
        return crate::screens::editor_form_ffi::save_triggers();
    }
    e.process(&mut Host, entity as usize)
}

/// The viewport change's rectangle (four floats: left, top, right, bottom) and whether the UI is hidden.
///
/// # Safety
/// `rectangle` points at four floats.
pub unsafe fn ee_screens_see_viewport(event: &SeeEventRef, rectangle: *const f32, hidden: u8) {
    let r = unsafe { core::slice::from_raw_parts(rectangle, 4) };
    let rect = [r[0], r[1], r[2], r[3]];
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.set_viewport(rect, hidden != 0);
    }
}

/// The `EESEERust`'s destructor.
pub fn ee_screens_see_free(event: &SeeEventRef) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).take() {
        e.free(&mut Host);
    }
}
