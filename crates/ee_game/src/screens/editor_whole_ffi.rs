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
        editor_seax::elevation(&mut Seax)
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

/// The trigger area's rectangle -> out[0..4] = left, top, right, bottom.
///
/// # Safety
/// `out` points at four integers.
pub unsafe fn ee_screens_sew_area(action: &SewActionRef, out: *mut i32) {
    let r = action.with_ref(|a| a.area()).unwrap_or([0; 4]);
    unsafe { core::slice::from_raw_parts_mut(out, 4).copy_from_slice(&r) };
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

impl SeeHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        // three pointers (the host's p[0], p[1], p[2]), four integers, four floats; the toolkit's ops in Rust first
        if let Some(r) = crate::screens::editor_direct::see(op, p, i) {
            return r;
        }
        if op == crate::screens::editor_events::EE_SCREENS_SEE_OP_TERRAIN_CHANGE {
            if let Some(tab) = crate::screens::editor_groups_ffi::terrain_tab(p[0]) {
                // the list box as the control the tab's change reads (UIControl and UIEntity share the address)
                crate::screens::editor_terrain_ffi::ee_screens_setn_call(
                    &tab,
                    i[0] as u32,
                    p[1] as *mut c_void,
                    0.0,
                    0.0,
                );
            }
            return 0;
        }
        use crate::screens::editor_tabsx as tabsx;
        if let Some(r) = tabsx::see(&mut crate::screens::editor_sefmx::cpp, &mut tabsx::seex, op, p, i, f) {
            return r;
        }
        use crate::screens::editor_events as ev;
        if op == ev::EE_SCREENS_SEE_OP_MAX_PLAYERS {
            #[allow(clippy::unnecessary_cast)] // c_long: 32 bits on Windows, 64 on LP64
            let max = crate::gamecpp::records::g_fields().mMaxPlayers as i32;
            return max;
        }
        let statement = match op {
            ev::EE_SCREENS_SEE_OP_HAS_EDITOR => ev::EE_SCREENS_SEEX_HAS_EDITOR,
            ev::EE_SCREENS_SEE_OP_EPOCH_COUNT => tabsx::EE_SCREENS_SEEX_EPOCH_COUNT,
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
    crate::gamecpp::records::ui_event(ui_event as usize).payload::<Mutex<Option<SeeKind>>>()
}

/// The event of `kind` (`EE_SCREENS_SEE_*`; `object` the quick save/load action); `None` for an unknown kind.
pub fn ee_screens_see_new(kind: u32, object: *mut c_void) -> Option<SeeEventRef> {
    SeeKind::new(&mut Host, kind, object as usize).map(|e| Arc::new(Mutex::new(Some(e))))
}

/// `ProcessEvent`: the event's `form` and control `entity`.
pub fn ee_screens_see_process(event: &SeeEventRef, form: *mut c_void, entity: *mut c_void) -> i32 {
    let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return 0;
    };
    if e == SeeKind::SaveTriggersOnly {
        return crate::screens::editor_form_ffi::save_triggers();
    }
    if let SeeKind::Text { import } = e {
        return crate::screens::editor_selt_ffi::ee_screens_seia_event(form, import);
    }
    e.process_in(&mut Host, form as usize, entity as usize)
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

/// The hide-UI event's views (four floats each: left, top, right, bottom), posted while the box is unchecked and
/// checked (`EESETriggerScreen::Enter`; the original's inline `SetRectangles` on the event's two rectangles).
///
/// # Safety
/// `unchecked` and `checked` point at four floats.
pub unsafe fn ee_screens_see_hide_ui_views(event: &SeeEventRef, unchecked: *const f32, checked: *const f32) {
    let (u, c) = unsafe { (core::slice::from_raw_parts(unchecked, 4), core::slice::from_raw_parts(checked, 4)) };
    let (u, c) = ([u[0], u[1], u[2], u[3]], [c[0], c[1], c[2], c[3]]);
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.set_hide_ui_views(u, c);
    }
}

/// The slider event's label, NUL-terminated format, scale and offset (`EESEESliderChange`'s constructor).
///
/// # Safety
/// `format` is NUL-terminated (or NULL).
pub unsafe fn ee_screens_see_slider(
    event: &SeeEventRef,
    label: *mut c_void,
    format: *const core::ffi::c_char,
    scale: f32,
    offset: f32,
) {
    if !format.is_null() {
        let format = unsafe { core::ffi::CStr::from_ptr(format) }.to_bytes();
        if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            e.set_slider(label as usize, format, scale, offset);
        }
    }
}

/// A control the check box event shows and hides (`EESEECheckDisplay::mControls.push_back`).
pub fn ee_screens_see_push_control(event: &SeeEventRef, control: *mut c_void) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.push_control(control as usize);
    }
}

/// The object/area event's label, scenario combo box and area control (`EESEEUseObjectArea`'s constructor).
pub fn ee_screens_see_object_area(event: &SeeEventRef, label: *mut c_void, combo: *mut c_void, area: *mut c_void) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.set_object_area(label as usize, combo as usize, area as usize);
    }
}

/// The effect editors' events' objects (`EESETSETCAMGModifyObject`: the type and its two lists;
/// `EESETSETMSDCameraScrollChange`, `EESETSETSAAAttributeChange`: the type and the effect's controls, `c` NULL).
pub fn ee_screens_see_objects(event: &SeeEventRef, a: *mut c_void, b: *mut c_void, c: *mut c_void) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.set_objects(a as usize, b as usize, c as usize);
    }
}

/// A slider event of `kind` (`EE_SCREENS_SEE_SLIDER_CHANGE` or `EE_SCREENS_SEE_UNIT_LIMIT`) made with its label,
/// format, scale and offset (`EESEENewSliderChange`, `EESEENewUnitLimit`).
///
/// # Safety
/// `format` is NUL-terminated (or NULL).
pub unsafe fn ee_screens_see_new_slider(
    kind: u32,
    label: *mut c_void,
    format: *const core::ffi::c_char,
    scale: f32,
    offset: f32,
) -> Option<SeeEventRef> {
    let event = ee_screens_see_new(kind, core::ptr::null_mut())?;
    unsafe { ee_screens_see_slider(&event, label, format, scale, offset) };
    Some(event)
}

/// An `EESEEUseObjectArea` made with its label, combo box and area control (`EESEENewUseObjectArea`).
pub fn ee_screens_see_new_object_area(
    label: *mut c_void,
    combo: *mut c_void,
    area: *mut c_void,
) -> Option<SeeEventRef> {
    let event =
        ee_screens_see_new(crate::screens::editor_events::EE_SCREENS_SEE_USE_OBJECT_AREA, core::ptr::null_mut())?;
    ee_screens_see_object_area(&event, label, combo, area);
    Some(event)
}

/// An effect editor's event of `kind` made with its objects (`EESEENewObjects`).
pub fn ee_screens_see_new_objects(kind: u32, a: *mut c_void, b: *mut c_void, c: *mut c_void) -> Option<SeeEventRef> {
    let event = ee_screens_see_new(kind, core::ptr::null_mut())?;
    ee_screens_see_objects(&event, a, b, c);
    Some(event)
}

/// The `EESEERust`'s destructor.
pub fn ee_screens_see_free(event: &SeeEventRef) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).take() {
        e.free(&mut Host);
    }
}
