//! `extern "C"` for the scenario editor's unit tab whole in Rust (`editor_unit.rs`): the object `EESEUnit` holds,
//! made, called and freed by it. The shared control ops (below 100) are `ee_screenscpp_sepl`
//! (`Scenario Editor/EESERBUnitTypes.cpp`), the tab's own `ee_screenscpp_seun` (`Scenario Editor/EESEUnit.cpp`).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_unit::UnitTab;

struct Host;

/// A statement that only reads or writes a member of a Rust record (were `ee_screenscpp_seunx` cases): the class
/// p1's placeable flags, the tech node p1's data's kind and id, the unit p1's id, the tab p1's gate's and wall's
/// members (their records through `GATE_FIELDS` / `WALL_FIELDS`); None for the C++'s.
///
/// # Safety
/// p1 is the live object the statement names.
unsafe fn record(op: u32, p: [usize; 3], i: &[i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::gamecpp::records::{pl_rts, uc_fields, un_rts};
    use crate::screens::editor_seunx::*;
    use ee_sim::world::view::{ClassView, WorldRead};
    // SAFETY: (every read) the live object's record, as the C++ statements read it
    unsafe {
        let node = || {
            &*((*ee_sim::tech::tree_objects::node(p[1] as usize)).mData
                as *const ee_sim::tech::nodes::EeTechNodeDataFields)
        };
        const GATE: u32 = ee_sim::unit_ids::EEUnitCategory::kUnitCategoryGate as u32;
        // `gUnitClassTable[k]` (None for an empty slot)
        let table = |k: i32| {
            let t = WorldRead::begin();
            ClassView::by_index(&t, k as usize).map(|c| c.handle())
        };
        // the unit u's `mUnitClass`
        let class_of = |u: usize| crate::gamecpp::records::unit_class(u);
        // the tab p1's placement records (its Rust-owned `EeScreensSeUnitParts`)
        let gate = || crate::screens::editor_more_direct::unit_gate(p[1]);
        let wall = || crate::screens::editor_more_direct::unit_wall(p[1]);
        Some(match op {
            // the unit class table, a class's and a unit's class's gate category and technology, a player's id
            EE_SCREENS_SEUNX_CLASS_EXISTS => table(i[0]).is_some() as i32,
            EE_SCREENS_SEUNX_CLASS_TECH => table(i[0]).map_or(0, |c| (*uc_fields(c as usize)).mTechnology as i32),
            EE_SCREENS_SEUNX_CLASS => {
                *(p[0] as *mut usize) = table(i[0]).unwrap_or(0) as usize;
                0
            }
            EE_SCREENS_SEUNX_PLAYER_ID => (*pl_rts(p[1])).mPlayerID as i32,
            // the node p1's unit class (the trees are Rust's)
            EE_SCREENS_SEUNX_NODE_UNIT_CLASS => {
                crate::tech_tree::objects::ee_gamecpp_tech_obj_unit_class(p[1] as *mut c_void, 0) as i32
            }
            EE_SCREENS_SEUNX_CLASS_IS_GATE => ((*uc_fields(p[1])).mCategory == GATE) as i32,
            EE_SCREENS_SEUNX_UNIT_IS_GATE => ((*uc_fields(class_of(p[1]))).mCategory == GATE) as i32,
            // the gate placement from the unit p2: its class's technology, its class, its player's id
            EE_SCREENS_SEUNX_GATE_TECH_OF_UNIT => {
                gate().technology = (*uc_fields(class_of(p[2]))).mTechnology as i32;
                0
            }
            EE_SCREENS_SEUNX_GATE_CLASS_OF_UNIT => {
                gate().unit_class = class_of(p[2]) as *mut c_void;
                0
            }
            EE_SCREENS_SEUNX_GATE_INITIALIZE_OF_UNIT => {
                let t = WorldRead::begin();
                let id = crate::gamecpp::records::arena_unit_view(&t, p[2] as u64)
                    .and_then(|u| u.player())
                    .map_or(0, |pl| pl.id() as i32);
                crate::screens::placement_ffi::ee_screens_gate_initialize(gate(), id);
                0
            }
            // the placement action p1 (passed through to `sew` which reads its `mAction`) into the out slot p0
            EE_SCREENS_SEUNX_SEW_ACTION => {
                *(p[0] as *mut usize) = p[1];
                0
            }
            EE_SCREENS_SEUNX_WALL_START | EE_SCREENS_SEUNX_WALL_END => {
                let w = wall();
                let at = if op == EE_SCREENS_SEUNX_WALL_START { w.start } else { w.end };
                f[0] = at.x;
                f[1] = at.y;
                0
            }
            EE_SCREENS_SEUNX_WALL_TECH => wall().technology,
            EE_SCREENS_SEUNX_WALL_STATE => wall().state as i32,
            EE_SCREENS_SEUNX_WALL_SET_TECH => {
                wall().technology = i[0];
                0
            }
            EE_SCREENS_SEUNX_WALL_CANCEL => {
                crate::screens::placement_ffi::ee_screens_wall_cancel(wall());
                0
            }
            EE_SCREENS_SEUNX_WALL_INITIALIZE => {
                crate::screens::placement_ffi::ee_screens_wall_initialize(wall(), i[0]);
                0
            }
            EE_SCREENS_SEUNX_GATE_TILE_X => gate().tile_x,
            EE_SCREENS_SEUNX_GATE_TILE_Y => gate().tile_y,
            EE_SCREENS_SEUNX_GATE_TECH => gate().technology,
            EE_SCREENS_SEUNX_GATE_DIRECTION => gate().direction,
            EE_SCREENS_SEUNX_SET_DIRECTION => {
                gate().direction = i[0];
                0
            }
            EE_SCREENS_SEUNX_GATE_SET_TECH => {
                gate().technology = i[0];
                0
            }
            EE_SCREENS_SEUNX_GATE_SET_WALL_TYPE => {
                gate().wall_type = i[0];
                0
            }
            EE_SCREENS_SEUNX_GATE_SET_CLASS => {
                gate().unit_class = p[2] as *mut c_void;
                0
            }
            EE_SCREENS_SEUNX_GATE_CANCEL => {
                crate::screens::placement_ffi::ee_screens_gate_cancel(gate());
                0
            }
            EE_SCREENS_SEUNX_GATE_INITIALIZE => {
                crate::screens::placement_ffi::ee_screens_gate_initialize(gate(), i[0]);
                0
            }
            EE_SCREENS_SEUNX_GAIA_PLACEABLE => (*uc_fields(p[1])).mIsGaiaPlaceable as i32,
            EE_SCREENS_SEUNX_PLAYER_PLACEABLE => (*uc_fields(p[1])).mIsPlayerPlaceable as i32,
            EE_SCREENS_SEUNX_NODE_KIND => node().mKind as i32,
            EE_SCREENS_SEUNX_NODE_ID => node().mID as i32,
            EE_SCREENS_SEUNX_UNIT_ID => (*un_rts(p[1])).mUnitID as i32,
            _ => return None,
        })
    }
}

/// The placement action's calls (`ee_screens_sew_*`, editor_whole_ffi.rs) for the composed ops.
fn sew(call: crate::screens::editor_seunx::SewCall) -> i32 {
    use crate::screens::editor_seunx::SewCall;
    use crate::screens::editor_whole_ffi::*;
    let get = |a: usize| -> Option<crate::screens::editor_whole::SewActionRef> {
        if a == 0 {
            return None;
        }
        // SAFETY: live EESEARust action
        unsafe { (*crate::screens::editor_seax::ga_fields(a)).mAction.clone() }
    };
    match call {
        SewCall::Wall(a, x0, y0, x1, y1, player, tech) => {
            if let Some(s) = get(a) {
                ee_screens_sew_wall(&s, x0, y0, x1, y1, player, tech);
            }
        }
        SewCall::Gate(a, x, y, player, tech, direction) => {
            if let Some(s) = get(a) {
                ee_screens_sew_gate(&s, x, y, player, tech, direction);
            }
        }
        SewCall::Moving(a) => return get(a).map_or(0, |s| ee_screens_sew_moving(&s) as i32),
        SewCall::Cancel(a) => {
            if let Some(s) = get(a) {
                ee_screens_sew_cancel(&s);
            }
        }
        SewCall::PickUp(a, id) => {
            if let Some(s) = get(a) {
                ee_screens_sew_pick_up(&s, id);
            }
        }
        SewCall::PutDown(a) => {
            if let Some(s) = get(a) {
                ee_screens_sew_put_down(&s);
            }
        }
        SewCall::PlaceUnit(a, player) => {
            if let Some(s) = get(a) {
                ee_screens_sew_place_unit(&s, player);
            }
        }
    }
    0
}

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 300 {
                if let Some(r) = crate::screens::editor_direct::seun(op, p.map(|x| x as usize), i) {
                    return r;
                }
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    // the statement sequences composed in Rust (editor_seunx.rs) over the C++'s single statements
                    let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]| -> i32 {
                        if let Some(r) = crate::screens::editor_seunx::ge_op(op, p, f) {
                            return r;
                        }
                        if let Some(r) =
                            record(op, p, i, f).or_else(|| crate::screens::editor_shells::seunx(op, p, i, f))
                        {
                            return r;
                        }
                        if let Some(r) = crate::screens::editor_sefmx_direct::seunx(op, p, i, f) {
                            return r;
                        }
                        // player p1's GetTechTree()->Get(i0) into the out slot (the tree is Rust's)
                        if op == crate::screens::editor_seunx::EE_SCREENS_SEUNX_TREE_NODE {
                            use crate::tech_tree::objects::{get, player_tree};
                            *(p[0] as *mut usize) = get(player_tree(p[1]), i[0] as i32);
                            return 0;
                        }
                        0
                    };
                    let q = p.map(|v| v as usize);
                    match crate::screens::editor_seunx::compose(&mut x, &mut sew, op, q, i, f) {
                        Some(r) => r,
                        None => crate::screens::editor_sefmx_direct::seunx(op, q, i, f).unwrap_or(0),
                    }
                })
            } else {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
                })
            }
        }
    }
}

/// The unit tab (opaque to C++).
pub struct EeScreensSeUnit(UnitTab);

/// The tab's members without arguments: `Update`, `Leave`, `Enter`, `UpdateKeys`, `PlaceWall`, `EndWall`,
/// `PlaceGate`, `EndGate`, `ReselectUnitType`, `SelectUnitType`, `UpdateSelection`, `RefreshUnitList`.
pub const EE_SCREENS_SEUN_UPDATE: u32 = 1;
pub const EE_SCREENS_SEUN_LEAVE: u32 = 2;
pub const EE_SCREENS_SEUN_ENTER: u32 = 3;
pub const EE_SCREENS_SEUN_UPDATE_KEYS: u32 = 4;
pub const EE_SCREENS_SEUN_PLACE_WALL: u32 = 5;
pub const EE_SCREENS_SEUN_END_WALL: u32 = 6;
pub const EE_SCREENS_SEUN_PLACE_GATE: u32 = 7;
pub const EE_SCREENS_SEUN_END_GATE: u32 = 8;
pub const EE_SCREENS_SEUN_RESELECT: u32 = 9;
pub const EE_SCREENS_SEUN_SELECT: u32 = 10;
pub const EE_SCREENS_SEUN_UPDATE_SELECTION: u32 = 11;
pub const EE_SCREENS_SEUN_REFRESH: u32 = 12;
/// The build tools' `Cancel` (p the C++ tool): `cancel_gate`, `cancel_wall`.
pub const EE_SCREENS_SEUN_CANCEL_GATE: u32 = 2000;
pub const EE_SCREENS_SEUN_CANCEL_WALL: u32 = 2001;
/// With an argument `a`: `ShowCargo(a != 0)`, `MouseMove(x, y)`; `ShowUnitStatus(p)`, `Draw(p: the rectangle)`.
pub const EE_SCREENS_SEUN_SHOW_CARGO: u32 = 13;
pub const EE_SCREENS_SEUN_MOUSE_MOVE: u32 = 14;
pub const EE_SCREENS_SEUN_SHOW_UNIT: u32 = 15;
pub const EE_SCREENS_SEUN_DRAW: u32 = 16;
/// Values: `GetLayer`, `GetSortMode`, the unit under the mouse, the placement flags (1 placing, 2 a wall, 4 a gate,
/// 8 a held gate), the palette, sort and owner last listed; `GetRotationAngle` through `ee_screens_seun_angle`.
pub const EE_SCREENS_SEUN_GET_LAYER: u32 = 20;
pub const EE_SCREENS_SEUN_GET_SORT: u32 = 21;
pub const EE_SCREENS_SEUN_GET_UNDER_MOUSE: u32 = 22;
pub const EE_SCREENS_SEUN_GET_FLAGS: u32 = 23;
pub const EE_SCREENS_SEUN_GET_LISTED_MODE: u32 = 24;
pub const EE_SCREENS_SEUN_GET_LISTED_SORT: u32 = 25;
pub const EE_SCREENS_SEUN_GET_LISTED_LAYER: u32 = 26;
/// Handles: the selection tool.
pub const EE_SCREENS_SEUN_GET_SELECT_UNITS: u32 = 27;

/// `EESEUnit`'s constructor: every control made on `form` from the control index `*index` (advanced); `shell` is
/// the C++ `EESEUnit` (its build tools), `players` the editor's player combo box. Freed by `ee_screens_seun_free`.
///
/// # Safety
/// `index` points at the form's next control index.
pub unsafe fn ee_screens_seun_new(
    shell: *mut c_void,
    form: *mut c_void,
    players: *mut c_void,
    index: *mut u32,
) -> *mut EeScreensSeUnit {
    let mut next = unsafe { *index };
    let u = UnitTab::new(&mut Host, shell as usize, form as usize, players as usize, &mut next);
    unsafe { *index = next };
    Box::into_raw(Box::new(EeScreensSeUnit(u)))
}

/// The destructor: every control deleted, the actions, bitmaps and event released (the original's order), the
/// object freed.
///
/// # Safety
/// `tab` comes from `ee_screens_seun_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_seun_free(tab: *mut EeScreensSeUnit) {
    if tab.is_null() {
        return;
    }
    let b = unsafe { Box::from_raw(tab) };
    b.0.destroy(&mut Host);
}

/// One of the tab's members (`EE_SCREENS_SEUN_UPDATE` ...) with its arguments (`a`, `x`, `y`, `p`).
///
/// # Safety
/// `tab` comes from `ee_screens_seun_new` (or is NULL); `p` is what the member takes.
pub unsafe fn ee_screens_seun_call(tab: *const EeScreensSeUnit, what: u32, a: i32, x: f32, y: f32, p: *mut c_void) {
    if tab.is_null() {
        return;
    }
    // shared: a host call can come back into the tab (a build tool's Build or Cancel, a sort radio's event)
    let u = unsafe { &(*tab).0 };
    let h = &mut Host;
    match what {
        EE_SCREENS_SEUN_UPDATE => u.update(h),
        EE_SCREENS_SEUN_LEAVE => u.leave(h),
        EE_SCREENS_SEUN_ENTER => u.enter(h),
        EE_SCREENS_SEUN_UPDATE_KEYS => u.update_keys(h),
        EE_SCREENS_SEUN_PLACE_WALL => u.place_wall(h),
        EE_SCREENS_SEUN_END_WALL => u.end_wall(h),
        EE_SCREENS_SEUN_PLACE_GATE => u.place_gate(h),
        EE_SCREENS_SEUN_END_GATE => u.end_gate(h),
        EE_SCREENS_SEUN_RESELECT => u.reselect_unit_type(h),
        EE_SCREENS_SEUN_SELECT => u.select_unit_type(h),
        EE_SCREENS_SEUN_UPDATE_SELECTION => u.update_selection(h),
        EE_SCREENS_SEUN_REFRESH => u.refresh_unit_list(h),
        EE_SCREENS_SEUN_SHOW_CARGO => u.show_cargo(h, a != 0),
        EE_SCREENS_SEUN_MOUSE_MOVE => u.mouse_move(h, x, y),
        EE_SCREENS_SEUN_SHOW_UNIT => u.show_unit_status(h, p as usize),
        EE_SCREENS_SEUN_DRAW => u.draw(h, p as usize),
        EE_SCREENS_SEUN_CANCEL_GATE => u.cancel_gate(h, p as usize),
        EE_SCREENS_SEUN_CANCEL_WALL => u.cancel_wall(h, p as usize),
        _ => {}
    }
}

/// One of the tab's values (`EE_SCREENS_SEUN_GET_LAYER` ...); `SetUnitUnderMouse` with `EE_SCREENS_SEUN_GET_UNDER_MOUSE`
/// through `ee_screens_seun_set_under_mouse`.
///
/// # Safety
/// `tab` comes from `ee_screens_seun_new` (or is NULL).
pub unsafe fn ee_screens_seun_get(tab: *const EeScreensSeUnit, what: u32) -> i32 {
    if tab.is_null() {
        return 0;
    }
    let u = unsafe { &(*tab).0 };
    let h = &mut Host;
    match what {
        EE_SCREENS_SEUN_GET_LAYER => u.get_layer(h),
        EE_SCREENS_SEUN_GET_SORT => u.get_sort_mode(h),
        EE_SCREENS_SEUN_GET_UNDER_MOUSE => u.under_mouse.get(),
        EE_SCREENS_SEUN_GET_FLAGS => {
            u.placing.get() as i32
                | (u.placing_wall.get() as i32) << 1
                | (u.placing_gate.get() as i32) << 2
                | (u.gate_held.get() as i32) << 3
        }
        EE_SCREENS_SEUN_GET_LISTED_MODE => u.type_mode.get(),
        EE_SCREENS_SEUN_GET_LISTED_SORT => u.sort_mode.get(),
        EE_SCREENS_SEUN_GET_LISTED_LAYER => u.layer.get(),
        _ => 0,
    }
}

/// A handle of the tab (`EE_SCREENS_SEUN_GET_SELECT_UNITS`).
///
/// # Safety
/// `tab` comes from `ee_screens_seun_new` (or is NULL).
pub unsafe fn ee_screens_seun_handle(tab: *const EeScreensSeUnit, what: u32) -> *mut c_void {
    if tab.is_null() {
        return core::ptr::null_mut();
    }
    let u = unsafe { &(*tab).0 };
    match what {
        EE_SCREENS_SEUN_GET_SELECT_UNITS => u.select_units as *mut c_void,
        _ => core::ptr::null_mut(),
    }
}

/// `SetUnitUnderMouse`.
///
/// # Safety
/// `tab` comes from `ee_screens_seun_new` (or is NULL).
pub unsafe fn ee_screens_seun_set_under_mouse(tab: *const EeScreensSeUnit, unit: i32) {
    if !tab.is_null() {
        unsafe { &(*tab).0 }.under_mouse.set(unit);
    }
}

/// `GetRotationAngle`: the rotation button's yaw.
///
/// # Safety
/// `tab` comes from `ee_screens_seun_new` (or is NULL).
pub unsafe fn ee_screens_seun_angle(tab: *const EeScreensSeUnit) -> f32 {
    if tab.is_null() {
        return 0.0;
    }
    unsafe { &(*tab).0 }.rotation_angle(&mut Host)
}
