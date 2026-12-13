//! `extern "C"` for the scenario editor's actions whole in Rust (`editor_whole.rs`): the record an `EESEARust`
//! (`ee/EESEARust.h`) holds, made, begun, run and freed by it, and the calls of the actions' users (the rotation,
//! the trigger area's corner, the wall and gate placements). The host is `ee_screenscpp_sew` (`Scenario Editor
//! Actions/EESEARust.cpp`), its sequences composed in `editor_seax.rs`.

use core::ffi::c_void;

use std::sync::{Arc, Mutex};

use ee_base::math::types::GeTransformation;

use crate::screens::editor_events::{SeeHost, SeeKind};
use crate::screens::editor_place::SepHost;
use crate::screens::editor_seax;
use crate::screens::editor_seax_ffi::Seax;
use crate::screens::editor_whole::{SewAction, SewActionRef, SewElevation, SewGate, SewHost, SewWall};

struct Host;

impl SepHost for Host {
    fn parts(&mut self, id: i32, out: &mut [i32]) -> usize {
        editor_seax::parts(&mut Seax, id, out)
    }
    fn sep(&mut self, op: u32, p: usize, t: &mut GeTransformation, i: &mut [i32; 8], f: &mut [f32; 4]) -> i32 {
        if let Some(r) = editor_seax::sep(&mut Seax, op, t, i, f) {
            return r;
        }
        crate::screens::editor_seax_ffi::host(editor_seax::EE_SCREENS_SEAX_SEP + op, p, 0, Some(t), i, f) as i32
    }
}

impl SewHost for Host {
    fn localize(&mut self, job: &super::editor_selt::Localization) {
        super::editor_selt_ffi::run_localization(job);
    }
    fn random_map(&mut self, players: &[i32], local: i32, style: i32, epoch: i32, size: i32) -> [f32; 3] {
        editor_seax::random_map(&mut Seax, players, local, style, epoch, size)
    }
    fn op(&mut self, op: u32, p: usize, i: &mut [i32; 8], f: &mut [f32; 4]) -> i32 {
        if let Some(r) = editor_seax::sew(&mut Seax, op, p, i, f) {
            return r;
        }
        crate::screens::editor_seax_ffi::host(editor_seax::EE_SCREENS_SEAX_SEW + op, p, 0, None, i, f) as i32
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
    owner: usize,
    kind: u32,
    object: usize,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
) -> Option<SewActionRef> {
    SewAction::new(&mut Host, owner, kind, object, a, b, c, d).map(SewActionRef::from_action)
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
/// `t` is the unit's row-major transformation.
pub fn ee_screens_sew_place_push(
    action: &SewActionRef,
    player: i32,
    unit_type: i32,
    t: &[[f32; 4]; 4],
    animation: i32,
) {
    let transformation = GeTransformation { m: *t };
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

/// Resolve a scenario event without borrowing the queue's storage.
pub fn see_from_ui_event(handle: usize) -> Option<SeeEventRef> {
    crate::screens::game_event::lookup(handle)?.handler::<crate::screens::cpp_events::ScenarioEvent>()?.0.clone()
}

/// The event of `kind` (`EE_SCREENS_SEE_*`; `object` the quick save/load action); `None` for an unknown kind.
pub fn ee_screens_see_new(kind: u32, object: *mut c_void) -> Option<SeeEventRef> {
    SeeKind::new(&mut Host, kind, object as usize).map(|e| Arc::new(Mutex::new(Some(e))))
}

/// `ProcessEvent`: the event’s control `entity`.
pub fn ee_screens_see_process(event: &SeeEventRef, entity: usize) -> i32 {
    let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return 0;
    };
    if e == SeeKind::SaveTriggersOnly {
        return crate::screens::editor_form_ffi::save_triggers();
    }
    e.process(&mut Host, entity)
}

/// The viewport change's rectangle (four floats: left, top, right, bottom) and whether the UI is hidden.
pub fn ee_screens_see_viewport(event: &SeeEventRef, rect: [f32; 4], hidden: bool) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.set_viewport(rect, hidden);
    }
}

/// The `EESEERust`'s destructor.
pub fn ee_screens_see_free(event: &SeeEventRef) {
    // Freeing the action can reenter the editor. Unlock before the callback.
    let removed = event.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(e) = removed {
        e.free(&mut Host);
    }
}
