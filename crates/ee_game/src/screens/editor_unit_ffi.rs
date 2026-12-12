//! Connect the Units tab to placement actions, the world picker and the editor model.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_unit::{classes, RotationInput, UnitSort, UnitTab, EE_SCREENS_SEUN_OP_LIST_ADD};

pub(crate) fn rotate(form: usize, input: RotationInput) {
    let mut turn = None;
    crate::screens::editor_form_ffi::update_model(form, |model| turn = model.unit_rotation.input(input));
    if let Some(angle) = turn {
        // Turning the selection may reenter the editor. Release both model locks first.
        crate::screens::shell_calls::rotate(&mut crate::screens::game_cpp::Ffi, angle);
    }
}

fn rotation_keys(form: usize) {
    use crate::screens::game_cpp::{Cpp, Ffi};
    for (key, direction) in [(0, -1), (1, 1)] {
        Ffi.sh_key_load(key);
        if Ffi.sh_key_just_pressed() {
            rotate(form, RotationInput::Press(direction));
        } else if Ffi.sh_key_just_unpressed() {
            rotate(form, RotationInput::Release(direction));
        }
    }
}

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
    use crate::screens::hud_ctl::Rec;
    use ee_sim::world::view::{ClassView, WorldRead};
    // SAFETY: (every read) the live object's record, as the C++ statements read it
    unsafe {
        // the node p1's data (a copy)
        let node = || crate::tech_tree::objects::nd(crate::tech_tree::objects::live(p[1]));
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
                crate::tech_tree::objects::unit_class(crate::tech_tree::objects::live(p[1]), 0)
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
                crate::screens::placement_ffi::ee_screens_gate_initialize(&Rec::new(gate()), id);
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
                crate::screens::placement_ffi::ee_screens_wall_cancel(&Rec::new(wall()));
                0
            }
            EE_SCREENS_SEUNX_WALL_INITIALIZE => {
                crate::screens::placement_ffi::ee_screens_wall_initialize(&Rec::new(wall()), i[0]);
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
                crate::screens::placement_ffi::ee_screens_gate_cancel(&Rec::new(gate()));
                0
            }
            EE_SCREENS_SEUNX_GATE_INITIALIZE => {
                crate::screens::placement_ffi::ee_screens_gate_initialize(&Rec::new(gate()), i[0]);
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
    fn command_press(
        &mut self,
        listener: usize,
        at: ee_base::math::types::Ge2DPoint,
    ) -> Option<ee_base::math::types::Ge3DPoint> {
        use crate::screens::cu_direct;
        let hit = cu_direct::point_at(at);
        if hit.is_none() {
            cu_direct::execute(listener, None, ee_base::input::ffi::keyboard_modifiers() as u32, None, false);
        }
        hit
    }
    fn command_target(
        &mut self,
        at: ee_base::math::types::Ge2DPoint,
        height: f32,
    ) -> (ee_base::math::types::Ge3DPoint, f32) {
        (crate::screens::cu_direct::ground(at, height), crate::screens::obj_direct::window_size(false) as f32)
    }
    fn rotate_units(&mut self, action: usize, angle: f32) {
        crate::screens::ui15a_direct::rotate_units(action, angle);
    }
    fn delete_at_mouse(&mut self) {
        let unit = crate::screens::tk_direct::pick_at_mouse(0);
        if unit != 0 {
            crate::screens::ui15a_direct::delete_unit(unit);
            crate::gamecpp::unit_dereference(unit as _);
        }
    }
    fn unit_view(&mut self) -> ee_base::math::types::GeRectangle {
        crate::screens::obj_direct::view_rect()
    }
    fn selection_bounds(&mut self, rect: Option<ee_base::math::types::GeRectangle>) {
        use crate::screens::{obj_direct::window_size, tk_direct::mouse_set_bounds};
        if let Some(view) = rect {
            mouse_set_bounds(view.left, view.top, view.right, view.bottom);
        } else {
            mouse_set_bounds(0.0, 0.0, window_size(false) as f32, window_size(true) as f32);
        }
    }
    fn select_world(&mut self, action: usize, rect: Option<ee_base::math::types::GeRectangle>) {
        crate::screens::ui14a_direct::select_world(action, rect, ee_base::input::ffi::keyboard_modifiers() as u32);
    }
    fn unit_status(&mut self, unit: usize) -> crate::screens::editor_unit::status::UnitStatus {
        let mut panel = Default::default();
        crate::screens::editor_world::host(
            crate::screens::editor_unit::EE_SCREENS_SEUN_OP_SHOW_UNIT,
            &mut [0; 4],
            &mut [0.0; 4],
            |_, _| {
                panel = crate::screens::editor_more_direct::unit_status(unit);
                0
            },
        );
        panel
    }

    fn cargo_row(&mut self, carrier: i32, index: i32) -> Option<(u32, Vec<u8>)> {
        let mut item = None;
        crate::screens::editor_world::host(
            crate::screens::editor_unit::EE_SCREENS_SEUN_OP_CARGO_ADD,
            &mut [carrier, index, 0, 0],
            &mut [0.0; 4],
            |_, _| {
                item = crate::screens::editor_seunx_direct::cargo_row(carrier, index);
                0
            },
        );
        item
    }

    fn class_row(&mut self, id: i32, sort: UnitSort) -> classes::ClassRow {
        use crate::screens::{hud_direct::resource_string, uit_direct as ui};
        let mut row = classes::ClassRow { id, ..Default::default() };
        crate::screens::editor_world::host(EE_SCREENS_SEUN_OP_LIST_ADD, &mut [id, 0, 0, 0], &mut [0.0; 4], |_, _| {
            let id = i64::from(id);
            row.rank = match sort {
                UnitSort::Alpha => 0,
                UnitSort::Epoch => ui::sh_class_epoch(id) as i32,
                UnitSort::Family => ui::sh_class_family(id) as i32,
            };
            row.name = resource_string(ui::sh_class_name_id(id)).unwrap_or_default().to_vec();
            0
        });
        row
    }

    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 300 {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    // the statement sequences composed in Rust (editor_seunx.rs) over the C++'s single statements
                    let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]| -> i32 {
                        if let Some(r) = record(op, p, i, f) {
                            return r;
                        }
                        if let Some(r) = crate::screens::editor_sefmx_direct::seunx(op, p, i, f) {
                            return r;
                        }
                        // player p1's GetTechTree()->Get(i0) into the out slot (the tree is Rust's)
                        if op == crate::screens::editor_seunx::EE_SCREENS_SEUNX_TREE_NODE {
                            use crate::tech_tree::objects::{get, player_tree};
                            *(p[0] as *mut usize) = crate::tech_tree::objects::handle_of(get(player_tree(p[1]), i[0]));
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

use crate::screens::editor_groups_ffi::unit_tab;
use std::sync::Arc;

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
/// Values: `GetLayer`, `GetSortMode`, the unit under the mouse, the placement flags (1 placing, 2 a wall, 4 a gate,
/// 8 a held gate), the palette, sort and owner last listed; `GetRotationAngle` through `ee_screens_seun_angle`.
pub const EE_SCREENS_SEUN_GET_LAYER: u32 = 20;
pub const EE_SCREENS_SEUN_GET_SORT: u32 = 21;
pub const EE_SCREENS_SEUN_GET_UNDER_MOUSE: u32 = 22;
pub const EE_SCREENS_SEUN_GET_FLAGS: u32 = 23;
pub const EE_SCREENS_SEUN_GET_LISTED_MODE: u32 = 24;
pub const EE_SCREENS_SEUN_GET_LISTED_SORT: u32 = 25;
pub const EE_SCREENS_SEUN_GET_LISTED_LAYER: u32 = 26;
/// Initialize the Units tab for the live form and reserve its logical replay slots.
pub(crate) fn ee_screens_seun_new(shell: usize, form: usize, index: &mut u32) -> Arc<UnitTab> {
    let model = crate::screens::editor_form_ffi::building_model(form);
    Arc::new(UnitTab::new(&mut Host, shell, form, index, model))
}

pub(crate) fn ee_screens_seun_free(tab: &UnitTab) {
    tab.destroy(&mut Host);
}

pub(crate) enum UnitEvent {
    Update,
    Leave,
    Enter,
    UpdateKeys,
    PlaceWall,
    EndWall,
    PlaceGate,
    EndGate,
    Reselect,
    Select,
    UpdateSelection,
    Refresh,
    ShowCargo(bool),
    MouseMove([f32; 2]),
    ShowUnit(usize),
    CancelGate(usize),
    CancelWall(usize),
}

impl UnitEvent {
    /// Convert replay and legacy shell slots once, before entering the tab.
    pub(crate) fn decode(slot: u32, show: bool, [x, y]: [f32; 2], target: usize) -> Option<Self> {
        Some(match slot {
            EE_SCREENS_SEUN_UPDATE => UnitEvent::Update,
            EE_SCREENS_SEUN_LEAVE => UnitEvent::Leave,
            EE_SCREENS_SEUN_ENTER => UnitEvent::Enter,
            EE_SCREENS_SEUN_UPDATE_KEYS => UnitEvent::UpdateKeys,
            EE_SCREENS_SEUN_PLACE_WALL => UnitEvent::PlaceWall,
            EE_SCREENS_SEUN_END_WALL => UnitEvent::EndWall,
            EE_SCREENS_SEUN_PLACE_GATE => UnitEvent::PlaceGate,
            EE_SCREENS_SEUN_END_GATE => UnitEvent::EndGate,
            EE_SCREENS_SEUN_RESELECT => UnitEvent::Reselect,
            EE_SCREENS_SEUN_SELECT => UnitEvent::Select,
            EE_SCREENS_SEUN_UPDATE_SELECTION => UnitEvent::UpdateSelection,
            EE_SCREENS_SEUN_REFRESH => UnitEvent::Refresh,
            EE_SCREENS_SEUN_SHOW_CARGO => UnitEvent::ShowCargo(show),
            EE_SCREENS_SEUN_MOUSE_MOVE => UnitEvent::MouseMove([x, y]),
            EE_SCREENS_SEUN_SHOW_UNIT => UnitEvent::ShowUnit(target),
            EE_SCREENS_SEUN_CANCEL_GATE => UnitEvent::CancelGate(target),
            EE_SCREENS_SEUN_CANCEL_WALL => UnitEvent::CancelWall(target),
            _ => return None,
        })
    }
}

pub(crate) fn send_unit_event(group: usize, event: UnitEvent) {
    if let Some(tab) = unit_tab(group) {
        dispatch_unit(&tab, event);
    }
}

pub(crate) fn dispatch_unit(u: &UnitTab, event: UnitEvent) {
    let h = &mut Host;
    match event {
        UnitEvent::Update => u.update(h),
        UnitEvent::Leave => {
            rotate(u.form, RotationInput::Cancel);
            u.leave(h);
        }
        UnitEvent::Enter => u.enter(h),
        UnitEvent::UpdateKeys => {
            u.update_keys(h);
            rotation_keys(u.form);
        }
        UnitEvent::PlaceWall => u.place_wall(h),
        UnitEvent::EndWall => u.end_wall(h),
        UnitEvent::PlaceGate => u.place_gate(h),
        UnitEvent::EndGate => u.end_gate(h),
        UnitEvent::Reselect => u.reselect_unit_type(h),
        UnitEvent::Select => u.select_unit_type(h),
        UnitEvent::UpdateSelection => u.update_selection(h),
        UnitEvent::Refresh => u.refresh_unit_list(h),
        UnitEvent::ShowCargo(show) => u.show_cargo(show),
        UnitEvent::MouseMove([x, y]) => u.mouse_move(h, x, y),
        UnitEvent::ShowUnit(target) => u.show_unit_status(h, target),
        UnitEvent::CancelGate(target) => u.cancel_gate(h, target),
        UnitEvent::CancelWall(target) => u.cancel_wall(h, target),
    }
}

/// Read a consistent set of placement flags, including during a build callback.
pub(crate) fn ee_screens_seun_get(tab: usize, what: u32) -> i32 {
    let Some(u) = unit_tab(tab) else { return 0 };
    let state = u.state();
    match what {
        EE_SCREENS_SEUN_GET_LAYER => u.get_layer(),
        EE_SCREENS_SEUN_GET_SORT => u.get_sort_mode(),
        EE_SCREENS_SEUN_GET_UNDER_MOUSE => state.under_mouse,
        EE_SCREENS_SEUN_GET_FLAGS => {
            state.placing as i32
                | (state.placing_wall as i32) << 1
                | (state.placing_gate as i32) << 2
                | (state.gate_held as i32) << 3
        }
        EE_SCREENS_SEUN_GET_LISTED_MODE => state.type_mode,
        EE_SCREENS_SEUN_GET_LISTED_SORT => state.sort_mode,
        EE_SCREENS_SEUN_GET_LISTED_LAYER => state.layer,
        _ => 0,
    }
}

pub(crate) fn ee_screens_seun_set_under_mouse(tab: usize, unit: i32) {
    if let Some(u) = unit_tab(tab) {
        u.set_under_mouse(unit);
    }
}

pub(crate) fn ee_screens_seun_angle(tab: usize) -> f32 {
    let Some(u) = unit_tab(tab) else { return 0. };
    let form = u.form;
    crate::screens::editor_form_ffi::unit_rotation(form).yaw()
}
