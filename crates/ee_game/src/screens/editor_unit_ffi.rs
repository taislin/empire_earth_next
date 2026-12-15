//! Connect the Units tab to placement actions, the world picker and the editor model.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_unit::{classes, RotationInput, UnitSort, UnitTab, EE_SCREENS_SEUN_OP_LIST_ADD};

pub(crate) fn rotate(form: usize, input: RotationInput) {
    if let Some((angle, owner, session)) = super::editor_form_ffi::rotate_units(form, input) {
        // Turning the selection may reenter the editor. Release both model locks first.
        crate::screens::shell_calls::rotate(&mut crate::screens::game_cpp::Ffi, angle, owner, &session);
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

/// The Units page holds keys, never untyped pointers. A placement keeps
/// the actual queue owner alive until its last in-flight callback returns.
/// A click or lasso gets fresh fields per gesture, so a later input cannot
/// change a selection still waiting in the action queue.
pub(super) enum UnitAction {
    Selection(u32),
    Placement { _owner: crate::gamecpp::game_actions_cpp_host::GameAction, payload: super::editor_whole::SewActionRef },
}

static ACTIONS: std::sync::Mutex<std::collections::BTreeMap<usize, Arc<UnitAction>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

impl UnitAction {
    pub(super) fn register(self) -> usize {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let key = NEXT.fetch_add(1, Ordering::Relaxed);
        let old = ACTIONS.lock().unwrap().insert(key, Arc::new(self));
        assert!(old.is_none());
        key
    }

    pub(super) fn placement(kind: u32) -> usize {
        let (action, payload) = crate::gamecpp::editor_actions_host::sea_new_with_payload(kind, 0, [0; 4]);
        Self::Placement { _owner: action, payload: payload.expect("known placement action") }.register()
    }

    fn lookup(key: usize) -> Option<Arc<Self>> {
        ACTIONS.lock().unwrap().get(&key).cloned()
    }

    fn selection(key: usize) -> Option<crate::gamecpp::game_actions_cpp_host::GameAction> {
        match Self::lookup(key)?.as_ref() {
            Self::Selection(kind) => Some(crate::gamecpp::game_actions_cpp_host::GameAction::new(*kind)),
            _ => None,
        }
    }
}

struct Host<'a>(&'a ee_sim::world::game_hooks::SharedWorld, &'static crate::sim_world::WorldCell);

/// A statement that only reads or writes a member of a Rust record (were `ee_screenscpp_seunx` cases): the class
/// p1's placeable flags, the tech node p1's data's kind and id, the unit p1's id, the tab p1's gate's and wall's
/// members. Other statements dispatch through the tab host.
fn record(
    owner: &crate::sim_world::WorldCell,
    op: u32,
    p: [usize; 3],
    i: &[i32; 4],
    f: &mut [f32; 4],
    out: &mut usize,
) -> Option<i32> {
    use crate::gamecpp::records::{try_with_unit_class_in, try_with_unit_in, unit_class_in};
    use crate::screens::editor_seunx::*;
    // the node p1's data (a copy)
    let node = || crate::tech_tree::objects::nd(crate::tech_tree::objects::live(p[1]));
    // the tab p1's placement records (its Rust-owned `EeScreensSeUnitParts`)
    let gate = || crate::screens::editor_more_direct::unit_gate(p[1]);
    let wall = || crate::screens::editor_more_direct::unit_wall(p[1]);
    Some(match op {
        // the unit class table, a class's and a unit's class's gate category and technology, a player's id
        EE_SCREENS_SEUNX_CLASS_EXISTS | EE_SCREENS_SEUNX_CLASS_TECH | EE_SCREENS_SEUNX_CLASS => {
            owner.inspect(std::panic::Location::caller(), |world| {
                let class = super::editor_world::class_at(world, i[0]);
                match op {
                    EE_SCREENS_SEUNX_CLASS_EXISTS => i32::from(class.is_some()),
                    EE_SCREENS_SEUNX_CLASS_TECH => class.map_or(0, |c| c.fields.mTechnology),
                    _ => {
                        *out = class.map_or(0, |c| c.as_handle() as usize);
                        0
                    }
                }
            })
        }
        EE_SCREENS_SEUNX_PLAYER_ID => {
            if p[1] == 0 {
                -1
            } else {
                crate::gamecpp::player_id(p[1]) as i32
            }
        }
        // the node p1's unit class (the trees are Rust's)
        EE_SCREENS_SEUNX_NODE_UNIT_CLASS => {
            crate::tech_tree::objects::unit_class(crate::tech_tree::objects::live(p[1]), 0)
        }
        EE_SCREENS_SEUNX_GAIA_PLACEABLE | EE_SCREENS_SEUNX_PLAYER_PLACEABLE | EE_SCREENS_SEUNX_CLASS_IS_GATE => owner
            .inspect(std::panic::Location::caller(), |world| {
                i32::from(world.unit_classes().by_handle(p[1] as u64).is_some_and(|class| placement_flag(op, class)))
            }),
        EE_SCREENS_SEUNX_UNIT_IS_GATE => {
            i32::from(try_with_unit_class_in(owner, p[1], |c| placement_flag(op, c)).unwrap_or(false))
        }
        // the gate placement from the unit p2: its class's technology, its class, its player's id
        EE_SCREENS_SEUNX_GATE_TECH_OF_UNIT => {
            let Some(tech) = try_with_unit_class_in(owner, p[2], |c| c.fields.mTechnology as i32) else {
                return Some(0);
            };
            gate().set(|tool| tool.technology = tech);
            0
        }
        EE_SCREENS_SEUNX_GATE_CLASS_OF_UNIT => {
            let class = unit_class_in(owner, p[2]);
            gate().set(|tool| tool.unit_class = class);
            0
        }
        EE_SCREENS_SEUNX_GATE_INITIALIZE_OF_UNIT => {
            let id = crate::screens::editor_tech::owner_id(p[2]);
            crate::screens::placement_ffi::ee_screens_gate_initialize(&gate(), id);
            0
        }
        // the placement action p1 (passed through to `sew` which reads its `mAction`) into the out slot p0
        EE_SCREENS_SEUNX_SEW_ACTION => {
            *out = p[1];
            0
        }
        EE_SCREENS_SEUNX_WALL_START | EE_SCREENS_SEUNX_WALL_END => {
            let w = wall().snapshot();
            let at = if op == EE_SCREENS_SEUNX_WALL_START { w.start } else { w.end };
            f[0] = at.x;
            f[1] = at.y;
            0
        }
        EE_SCREENS_SEUNX_WALL_TECH => wall().snapshot().technology,
        EE_SCREENS_SEUNX_WALL_STATE => wall().snapshot().state as i32,
        EE_SCREENS_SEUNX_WALL_SET_TECH => {
            wall().set(|tool| tool.technology = i[0]);
            0
        }
        EE_SCREENS_SEUNX_WALL_CANCEL => {
            crate::screens::placement_ffi::ee_screens_wall_cancel(&wall());
            0
        }
        EE_SCREENS_SEUNX_WALL_INITIALIZE => {
            crate::screens::placement_ffi::ee_screens_wall_initialize(&wall(), i[0]);
            0
        }
        EE_SCREENS_SEUNX_GATE_TILE_X => gate().snapshot().tile_x,
        EE_SCREENS_SEUNX_GATE_TILE_Y => gate().snapshot().tile_y,
        EE_SCREENS_SEUNX_GATE_TECH => gate().snapshot().technology,
        EE_SCREENS_SEUNX_GATE_DIRECTION => gate().snapshot().direction,
        EE_SCREENS_SEUNX_SET_DIRECTION => {
            gate().set(|tool| tool.direction = i[0]);
            0
        }
        EE_SCREENS_SEUNX_GATE_SET_TECH => {
            gate().set(|tool| tool.technology = i[0]);
            0
        }
        EE_SCREENS_SEUNX_GATE_SET_WALL_TYPE => {
            gate().set(|tool| tool.wall_type = i[0]);
            0
        }
        EE_SCREENS_SEUNX_GATE_SET_CLASS => {
            gate().set(|tool| tool.unit_class = p[2]);
            0
        }
        EE_SCREENS_SEUNX_GATE_CANCEL => {
            crate::screens::placement_ffi::ee_screens_gate_cancel(&gate());
            0
        }
        EE_SCREENS_SEUNX_GATE_INITIALIZE => {
            crate::screens::placement_ffi::ee_screens_gate_initialize(&gate(), i[0]);
            0
        }
        EE_SCREENS_SEUNX_NODE_KIND => node().mKind as i32,
        EE_SCREENS_SEUNX_NODE_ID => node().mID as i32,
        EE_SCREENS_SEUNX_UNIT_ID => try_with_unit_in(owner, p[1], |u| u.rts.mUnitID as i32).unwrap_or(-1),
        _ => return None,
    })
}

/// The placement action's calls (`ee_screens_sew_*`, editor_whole_ffi.rs) for the composed ops.
fn sew(
    owner: &'static crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    call: crate::screens::editor_seunx::SewCall,
) -> i32 {
    use crate::screens::editor_seunx::SewCall;
    use crate::screens::editor_whole_ffi::*;
    let action = UnitAction::lookup(match call {
        SewCall::Wall(a, ..)
        | SewCall::Gate(a, ..)
        | SewCall::Moving(a)
        | SewCall::Cancel(a)
        | SewCall::PickUp(a, ..)
        | SewCall::PutDown(a)
        | SewCall::PlaceUnit(a, ..) => a,
    });
    let Some(UnitAction::Placement { payload, .. }) = action.as_deref() else { return 0 };
    match call {
        SewCall::Wall(_, x0, y0, x1, y1, player, tech) => {
            ee_screens_sew_wall(payload, x0, y0, x1, y1, player, tech);
        }
        SewCall::Gate(_, x, y, player, tech, direction) => {
            ee_screens_sew_gate(
                payload,
                x,
                y,
                player,
                tech,
                direction,
                crate::gamecpp::ghost_preview::PlacementOwner::new(owner, session),
            );
        }
        SewCall::Moving(_) => return ee_screens_sew_moving(payload) as i32,
        SewCall::Cancel(_) => {
            ee_screens_sew_cancel(payload);
        }
        SewCall::PickUp(_, id) => {
            ee_screens_sew_pick_up(payload, id, crate::gamecpp::ghost_preview::PlacementOwner::new(owner, session));
        }
        SewCall::PutDown(_) => {
            ee_screens_sew_put_down(payload, crate::gamecpp::ghost_preview::PlacementOwner::new(owner, session));
        }
        SewCall::PlaceUnit(_, player) => {
            ee_screens_sew_place_unit(
                payload,
                player,
                crate::gamecpp::ghost_preview::PlacementOwner::new(owner, session),
            );
        }
    }
    0
}

impl SeplHost for Host<'_> {
    fn command_press(
        &mut self,
        listener: usize,
        at: ee_base::math::types::Ge2DPoint,
    ) -> Option<ee_base::math::types::Ge3DPoint> {
        use crate::screens::cu_direct;
        let hit = cu_direct::point_at(at);
        if hit.is_none() {
            if let Some(click) = UnitAction::selection(listener) {
                cu_direct::execute_fields(
                    &mut click.fields(),
                    None,
                    ee_base::input::ffi::keyboard_modifiers() as u32,
                    None,
                    false,
                );
            }
        }
        hit
    }
    fn command_target(
        &mut self,
        at: ee_base::math::types::Ge2DPoint,
        height: f32,
    ) -> (ee_base::math::types::Ge3DPoint, f32) {
        (
            crate::screens::cu_direct::ground(&self.0.camera.frame, at, height),
            crate::screens::obj_direct::window_size(false) as f32,
        )
    }
    fn rotate_units(&mut self, action: usize, angle: f32) {
        if let Some(UnitAction::Placement { payload, .. }) = UnitAction::lookup(action).as_deref() {
            super::editor_whole_ffi::ee_screens_sew_rotate(payload, angle);
        }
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
        if let Some(action) = UnitAction::selection(action) {
            super::ui14a_direct::select_world(
                &mut action.fields(),
                rect,
                ee_base::input::ffi::keyboard_modifiers() as u32,
            );
        }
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
                item = crate::screens::editor_seunx_direct::cargo_row(self.1, carrier, index);
                0
            },
        );
        item
    }

    fn class_row(&mut self, id: i32, sort: UnitSort) -> classes::ClassRow {
        use crate::screens::hud_direct::resource_string;
        let mut row = classes::ClassRow { id, ..Default::default() };
        crate::screens::editor_world::host(EE_SCREENS_SEUN_OP_LIST_ADD, &mut [id, 0, 0, 0], &mut [0.0; 4], |_, _| {
            let (rank, name_id) = self.1.inspect(std::panic::Location::caller(), |world| {
                let Some(c) = super::editor_world::class_at(world, id) else { return (0, 0) };
                let rank = match sort {
                    UnitSort::Alpha => 0,
                    UnitSort::Epoch => c.fields.mEpoch as i32,
                    UnitSort::Family => c.fields.mFamily as i32,
                };
                (rank, i64::from(c.fields.mNameStringID))
            });
            row.rank = rank;
            row.name = resource_string(name_id).unwrap_or_default().to_vec();
            0
        });
        row
    }

    fn unit_handle(&mut self, request: super::editor_unit::UnitHandle) -> usize {
        use super::editor_unit::{UnitHandle, EE_SCREENS_SEUN_OP_GATE_PLAYER, EE_SCREENS_SEUN_OP_WALL_PLAYER};
        let (op, object) = match request {
            UnitHandle::Action(kind) => {
                return super::editor_seunx::action(&mut |op, p, i, f, out| statement(self, op, p, i, f, out), kind)
            }
            UnitHandle::GatePlayer(gate) => (EE_SCREENS_SEUN_OP_GATE_PLAYER, gate),
            UnitHandle::WallPlayer(wall) => (EE_SCREENS_SEUN_OP_WALL_PLAYER, wall),
        };
        let mut result = 0;
        statement(self, op, [0, object, 0], &mut [0; 4], &mut [0.0; 4], &mut result);
        result
    }
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        if op == super::editor_unit::EE_SCREENS_SEUN_OP_RELEASE {
            let removed = ACTIONS.lock().unwrap().remove(&p[0]);
            drop(removed);
            return 0;
        }
        super::editor_world::host(op, i, f, |i, f| {
            use super::editor_unit::{EE_SCREENS_SEUN_OP_CLASS, EE_SCREENS_SEUN_OP_CLASS_COUNT};
            if op == EE_SCREENS_SEUN_OP_CLASS_COUNT {
                return self.1.inspect(std::panic::Location::caller(), |world| world.class_count() as i32);
            }
            if op == EE_SCREENS_SEUN_OP_CLASS {
                let facts = self
                    .1
                    .inspect(std::panic::Location::caller(), |world| super::editor_world::class_filters(world, i[0]));
                let Some((unit_type, flags)) = facts else { return 0 };
                i[1] = unit_type;
                return flags;
            }
            if op < 300 {
                return super::editor_direct::sepl(op, p, i, f);
            }
            super::editor_seunx::compose(
                &mut |op, p, i, f, out| statement(self, op, p, i, f, out),
                &mut |call| sew(self.1, self.0, call),
                op,
                p,
                i,
                f,
            )
            .unwrap_or_else(|| super::editor_sefmx_direct::seunx(self.1, self.0, op, p, i, f, &mut 0).unwrap_or(0))
        })
    }
}

fn statement(host: &Host<'_>, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4], out: &mut usize) -> i32 {
    if let Some(r) = record(host.1, op, p, i, f, out) {
        return r;
    }
    if let Some(r) = super::editor_sefmx_direct::seunx(host.1, host.0, op, p, i, f, out) {
        return r;
    }
    if op == super::editor_seunx::EE_SCREENS_SEUNX_TREE_NODE {
        use crate::tech_tree::objects::{get, handle_of, player_tree};
        *out = handle_of(get(player_tree(p[1]), i[0]));
    }
    0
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
    let (model, owner, session) = crate::screens::editor_form_ffi::building_tab(form);
    Arc::new(UnitTab::new(&mut Host(&session, owner), shell, form, index, model, session.clone(), owner))
}

pub(crate) fn ee_screens_seun_free(tab: &UnitTab) {
    tab.destroy(&mut Host(&tab.session, tab.owner));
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
    let h = &mut Host(&u.session, u.owner);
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
        EE_SCREENS_SEUN_GET_UNDER_MOUSE => u.under_mouse(),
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
