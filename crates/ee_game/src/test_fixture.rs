//! Direct Rust host implementations for the in-process UI fixture and EE-SIM drivers (TEST ONLY).
//!
//! Answers operations that read Rust-owned records or call Rust FFI directly, reducing the C++ host
//! switches in `src/Empire Earth/Empire Earth/EETestFixture.cpp` to only the minimal C++ glue that
//! still touches C++-only objects or layouts.

use std::ffi::c_void;
use std::ptr::null_mut;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint};
use ee_sim::units::goal_obj::EeUnitsGoalBase;
use ee_won_gui::btnobj::{ee_won_btn_call, EeWonBtnCall};
use ee_won_gui::compmade::{ee_won_btn_made, ee_won_comp_made_is, ee_won_label_made_text, EeWonMadeClass};
use ee_won_gui::compmem::{EeWonCompMembers, EE_WON_COMP_MEMBERS_AT};
use ee_won_gui::compobj::{ee_won_comp_call, ee_won_comp_game_host, EeWonCompCall};
use ee_won_gui::ctobj::{ct_call, EeWonCtCall, EeWonCtField};
use ee_won_gui::gamewin::{ee_won_win_queue_input, ee_won_wm_default, parts as win_parts};
use ee_won_gui::guihost::EeWonWbText;
use ee_won_gui::guistrobj::{data_units, gstring_units};
use ee_won_gui::listobj::{EeWonList, EeWonListCall};
use ee_won_gui::winobj::{EeWonWinCall, EeWonWinEvent};
use ee_won_gui::wmobj::{ee_won_wm_user_event, EeWonWmCall, EeWonWmField};
use ee_won_gui::wrapobj::ee_won_wrapt_call;
use ee_won_lobby::gameprv::{
    ee_won_lobby_game_screen_type, ee_won_lobby_on_lan_screen, ee_won_lobby_on_login_screen, ee_won_lobby_root_window,
};
use ee_won_lobby::modelobj::{shell_call, shell_get, EeWonModelCall, EeWonModelField};

use crate::fixture::ffi::ee_fixture_lobby_work;
use crate::fixture::host::{EeFixtureCall, EeFixtureOp};
use crate::gamecpp as gc;
use crate::sim_driver::sed_host::EeSimDriverSed;
use crate::sim_driver::sim_ops::EeSimDriverSim;

/// `kActionGetNextPatrolPoint` (unit_ids.h).
const K_ACTION_GET_NEXT_PATROL_POINT: i32 = 8020;
/// `kModifierShift` (lle_enums.h).
const K_MODIFIER_SHIFT: i64 = 1;
/// `WONAPI::WindowEventType` constants (WONEventTypes.h).
const INPUT_EVENT_MOUSE_MOVE: i32 = 2;
const INPUT_EVENT_MOUSE_DOWN: i32 = 3;
const INPUT_EVENT_MOUSE_UP: i32 = 6;
const INPUT_EVENT_KEY_CHAR: i32 = 10;

/// cbindgen:ignore
mod sys {

    pub(crate) use ee_sim::combat::cg_query::ee_units_cgq_is_seen_by;
    pub(crate) use ee_sim::combat::goal_objects::ee_combat_ground_target_point;
    pub(crate) use ee_sim::units::cu_body::game::ee_units_cu_body;
    pub(crate) use ee_sim::units::eu_body::game::ee_units_eu_can_gather;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
    pub(crate) use ee_sim::units::ghost_more::game::ee_units_ghost_more;
    pub(crate) use ee_sim::units::goal_calls::ee_units_location_goal_point;
    pub(crate) use ee_sim::units::group_host::ee_units_group_len;
    pub(crate) use ee_sim::units::group_host::ee_units_group_unit;
    pub(crate) use ee_sim::units::group_sweep::game::ee_units_group_command_sweep;
    pub(crate) use ee_sim::units::pm::ee_units_pm_step0;
    pub(crate) use ee_sim::units::script::ee_units_script_find;
    pub(crate) use ee_sim::units::uc_rest::game::ee_units_uc_rest_f;
    pub(crate) use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// Reads a `WONAPI::Component`'s `EeWonCompMembers` block in place.
///
/// # Safety
/// `h` must be a live `WONAPI::Component*`.
unsafe fn comp_members(h: u64) -> &'static EeWonCompMembers {
    unsafe { &*cptr::<EeWonCompMembers>(h as usize + EE_WON_COMP_MEMBERS_AT) }
}

/// Calls `shell_get` on a `LobbyModelObject*`.
fn model_get(h: u64, field: EeWonModelField) -> isize {
    shell_get(h as isize, field)
}

/// Calls `shell_call` with zero args on a `LobbyModelObject*`.
fn model_call(h: u64, call: EeWonModelCall) -> isize {
    shell_call(h as isize, call, 0, 0, 0)
}

/// Direct Rust answers for [`EeFixtureOp`] cases that previously bounced through `EETestFixture.cpp`'s
/// `EEFixtureHost`. Returns `None` for operations still handled by C++.
pub fn fixture_direct(c: &mut EeFixtureCall) -> Option<i64> {
    use ee_sim::units::cu_world::{EE_UNITS_CU_DO_CAN_DELETE, EE_UNITS_CU_DO_FIND_NEAREST_TOWN};
    use ee_sim::units::goal_obj::ee_units_goal_call;
    use ee_sim::units::rust_goal::{
        EE_UNITS_GOAL_GATHER_FIELDS, EE_UNITS_GOAL_PATROL_GROUP, EE_UNITS_GOAL_PATROL_TARGET,
    };
    use ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_DISTANCE_3D;
    use gc::records as rec;
    use EeFixtureOp as Op;

    let i = c.i;
    let r = unsafe {
        match c.op {
            Op::CanGetTo => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EEComplexUnit*
                i64::from(ee_sim::astar::cm_unit::ee_astar_cm_can_get_to(c.h, i[0] as i32, i[1] as i32))
            }
            Op::CalamityCount => {
                let m = gc::calamity_objects::calamity_manager();
                if m != 0 {
                    gc::calamity_objects::mgr(m).mCalamityClasses.len() as u32 as i64
                } else {
                    0
                }
            }
            Op::FxMessageType => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live NEMessage*
                i64::from((*(cptr::<crate::lle::netrecord::EeNeRecordObj>(c.h as usize))).message_type)
            }
            Op::FxMessageLocal => {
                if c.h == 0 {
                    return Some(0);
                }
                let cur = rec::world_current_player(rec::g_world());
                if cur != 0 {
                    // SAFETY: c.h is a live NEMessage*
                    let slot = { (*(cptr::<crate::lle::netrecord::EeNeRecordObj>(c.h as usize))).originating_slot };
                    let by_slot = gc::world::ee_gamecpp_world_player_by_slot(ptr(rec::g_world()), slot) as usize;
                    i64::from(by_slot == cur)
                } else {
                    0
                }
            }
            Op::FxMouseLock => {
                if !gc::globals::get!(gMouse).is_null() {
                    // SAFETY: gMouse is live
                    ee_base::ts::ee_ts_section_enter(rec::g_mouse_rts().mInputLock.cast());
                }
                0
            }
            Op::FxMouseUnlock => {
                if !gc::globals::get!(gMouse).is_null() {
                    // SAFETY: gMouse is live
                    ee_base::ts::ee_ts_section_leave(rec::g_mouse_rts().mInputLock.cast());
                }
                0
            }
            Op::FxMouseX => {
                c.f[0] = if !gc::globals::get!(gMouse).is_null() { rec::g_mouse_rts().mPosition.x } else { 0.0 };
                0
            }
            Op::FxMouseY => {
                c.f[0] = if !gc::globals::get!(gMouse).is_null() { rec::g_mouse_rts().mPosition.y } else { 0.0 };
                0
            }
            Op::FxModifierState => {
                (ee_base::input::ffi::ee_input_keyboard_modifiers(ee_base::input::system::system_keyboard()) & (1 | 2))
                    as i64
            }
            Op::FxTileSeenByLocal => {
                if c.h == 0 {
                    return Some(0);
                }
                i64::from(gc::map::tile_seen_by(c.h as usize, rec::world_current_player(rec::g_world())))
            }
            Op::FxCalamityClassAt => {
                let m = ptr::<c_void>(gc::calamity_objects::calamity_manager());
                if m.is_null() {
                    return Some(0);
                }
                gc::calamity_objects::ee_gamecpp_calamity_class_of(m, i[0] as u32) as usize as i64
            }
            Op::FxCastAtUnit => {
                let m = ptr::<c_void>(gc::calamity_objects::calamity_manager());
                if m.is_null() {
                    return Some(0);
                }
                i64::from(gc::calamity_objects::ee_gamecpp_calamity_create(
                    m,
                    2,
                    i[0] as u32,
                    i[1] as u32,
                    i[3] as u32,
                    0,
                    0,
                    i[2] as u32,
                ))
            }
            Op::FxCastAtLocation => {
                let m = ptr::<c_void>(gc::calamity_objects::calamity_manager());
                if m.is_null() {
                    return Some(0);
                }
                i64::from(gc::calamity_objects::ee_gamecpp_calamity_create(
                    m,
                    1,
                    i[0] as u32,
                    i[1] as u32,
                    0,
                    i[3] as i32,
                    i[4] as i32,
                    i[2] as u32,
                ))
            }
            Op::FxCastGlobal => {
                let m = ptr::<c_void>(gc::calamity_objects::calamity_manager());
                if m.is_null() {
                    return Some(0);
                }
                i64::from(gc::calamity_objects::ee_gamecpp_calamity_create(
                    m,
                    0,
                    i[0] as u32,
                    i[1] as u32,
                    0,
                    0,
                    0,
                    i[2] as u32,
                ))
            }
            Op::FxCalamityCount => {
                let m = gc::calamity_objects::calamity_manager();
                if m != 0 {
                    gc::calamity_objects::mgr(m).mCalamities.len() as i64
                } else {
                    0
                }
            }
            Op::FxCalamityEnumAt => {
                let m = gc::calamity_objects::calamity_manager();
                if m == 0 || i[0] < 0 {
                    return Some(0);
                }
                let cal = gc::calamity_objects::mgr(m).mCalamities.get(i[0] as usize).map_or(0, |&p| p as usize);
                if cal == 0 {
                    return Some(0);
                }
                let kl = rec::cal_links(cal).mClass as usize;
                if kl == 0 {
                    return Some(0);
                }
                // SAFETY: kl is a live EECalamityClass*
                (*rec::kl_fields(kl)).mClassEnum as u32 as i64
            }
            Op::FxCalamityTimeAlive => {
                let m = gc::calamity_objects::calamity_manager();
                if m == 0 || i[0] < 0 {
                    return Some(0);
                }
                let cal = gc::calamity_objects::mgr(m).mCalamities.get(i[0] as usize).map_or(0, |&p| p as usize);
                if cal == 0 {
                    return Some(0);
                }
                // SAFETY: cal is a live EECalamity*
                (*rec::cal_fields(cal)).mTimeAlive as i32 as i64
            }
            Op::CanDelete => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EEComplexUnit*
                i64::from({ sys::ee_units_cu_body(EE_UNITS_CU_DO_CAN_DELETE, ptr(c.h as usize), 0, 0, 0) } != 0)
            }
            Op::Distance => {
                if c.h == 0 {
                    c.f[0] = 0.0;
                    return Some(0);
                }
                // SAFETY: c.h is a live EEComplexUnit*
                c.f[0] = {
                    sys::ee_units_uc_rest_f(
                        EE_UNITS_UC_DO_R_DISTANCE_3D,
                        null_mut(),
                        ptr(c.h as usize),
                        0,
                        c.f[0],
                        c.f[1],
                        c.f[2],
                    )
                };
                0
            }
            Op::PatrolAction => {
                if c.h == 0 {
                    return Some(0);
                }
                let uc = rec::unit_class(c.h as usize);
                if uc == 0 {
                    return Some(0);
                }
                let script = rec::uc_links(uc).mAIScript.raw();
                if script == 0 {
                    return Some(0);
                }
                i64::from(sys::ee_units_script_find(script as u64, K_ACTION_GET_NEXT_PATROL_POINT) != 0)
            }
            Op::FxShiftModifier => K_MODIFIER_SHIFT,
            Op::FxMapSize => {
                if rec::g_rts().mMap.is_null() {
                    0
                } else {
                    rec::world_map_rts().mSize as i64
                }
            }
            Op::FxActiveGroup => {
                let idx = rec::g_fields().mCurrentPlayer as usize;
                let cur = if idx < 17 { rec::g_rts().mPlayers[idx] as usize } else { 0 };
                if cur != 0 {
                    // SAFETY: cur is the live current EEPlayer*
                    (*ee_sim::world::player_fields::objects_of(cur as u64)).mActiveGroup.raw() as i64
                } else {
                    0
                }
            }
            // SAFETY: c.h is a live EEGroup*
            Op::FxGroupUnitCount => {
                if c.h == 0 {
                    0
                } else {
                    sys::ee_units_group_len(ptr::<_>(c.h as usize)) as i64
                }
            }
            // SAFETY: c.h is a live EEGroup*
            Op::FxGroupUnit => {
                if c.h == 0 {
                    0
                } else {
                    sys::ee_units_group_unit(ptr::<_>(c.h as usize), i[0] as i32) as usize as i64
                }
            }
            // SAFETY: c.h is a live EEComplexUnit*
            Op::FxNearestTown => {
                if c.h == 0 {
                    0
                } else {
                    sys::ee_units_cu_body(EE_UNITS_CU_DO_FIND_NEAREST_TOWN, ptr(c.h as usize), 0, 0, 0)
                }
            }
            Op::FxGoalAttackTarget => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EEUnitGoal*
                gc::unit_ai_host::ee_gamecpp_goal_attack_target(cptr::<EeUnitsGoalBase>(c.h as usize)) as usize as i64
            }
            Op::Chat => {
                gc::wstr::add_chat_text(b"TEST chat line: the chat display (EEUICChatLine)");
                1
            }
            Op::SelectControl => {
                if c.h == 0 {
                    return Some(0);
                }
                const K_MAIN_GAME_SELECT_UNITS: u32 = 28;
                let form = ptr(c.h as usize);
                let count = ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlCount, 0, 0) as u32;
                if K_MAIN_GAME_SELECT_UNITS < count {
                    let ctl = ee_ui::direct::control(form, K_MAIN_GAME_SELECT_UNITS);
                    if ee_ui::direct::control_is(ctl, ee_ui::controlobj::EeUiControlKind::SelectUnits) {
                        ctl as usize as i64
                    } else {
                        0
                    }
                } else {
                    0
                }
            }
            #[cfg(not(test))]
            Op::PlayerUnit => {
                if c.h == 0 {
                    0
                } else {
                    crate::rts::units::player_unit(&mut ee_base::shim::ShimFfi, c.h as usize, i[0] as u32) as i64
                }
            }
            #[cfg(test)]
            Op::PlayerUnit => 0,
            Op::CanGather => {
                if c.h == 0 || c.h2 == 0 {
                    return Some(0);
                }
                // SAFETY: c.h and c.h2 are live EEUnit*
                i64::from(
                    {
                        sys::ee_units_eu_can_gather(
                            ptr(c.h as usize),
                            c.h2 as *mut c_void,
                            i[0],
                            i[1],
                            u8::from(i[2] != 0),
                            u8::from(i[3] != 0),
                        )
                    } != 0,
                )
            }
            Op::SeenBy => {
                if c.h == 0 || c.h2 == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EEUnit*, c.h2 is a live EEPlayer*
                i64::from(sys::ee_units_cgq_is_seen_by(c.h, c.h2, true))
            }
            Op::LastQueued => {
                if c.h == 0 {
                    return Some(0);
                }
                let queues = ee_sim::units::goals::unit_queues(c.h);
                if queues.is_empty() {
                    0
                } else {
                    // SAFETY: live goal queue of c.h
                    (*queues[0]).goals.last().map_or(0, |&goal| goal as i64)
                }
            }
            Op::FxScreenCount => {
                if gc::globals::get!(gRasterizer).is_null() {
                    0
                } else {
                    gc::rast::rast().screen_count() as i64
                }
            }
            Op::FxWindowAt => {
                let rast = gc::globals::get!(gRasterizer) as usize;
                if rast == 0 || i[0] < 0 || (i[0] as usize) >= gc::rast::rast().screen_count() as usize {
                    return Some(0);
                }
                // SAFETY: live rasterizer and valid screen index
                {
                    let r = ee_render::ge::cppobj::plain(rast);
                    (*ee_render::ge::rastobj::ee_ge_rast_screen(r, i[0] as u32)).window as usize as i64
                }
            }
            Op::FxWindowWidth | Op::FxWindowHeight => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live GEWindow*
                {
                    let w = ee_render::ge::cppobj::plain::<ee_render::ge::smallobj::EeGeWin>(c.h as usize);
                    ee_render::ge::smallobj::ee_ge_win_size(w, c.op == Op::FxWindowHeight) as i64
                }
            }
            Op::FxScreenEventOf => {
                if c.h == 0 {
                    return Some(-1);
                }
                let ev = ee_ui::direct::control_call(
                    ptr(c.h as usize),
                    ee_ui::controlobj::EeUiControlCall::TriggerEvent,
                    0x3f0,
                    0,
                ) as *mut c_void;
                if !ev.is_null() {
                    let f = rec::ui_event(ev as usize);
                    if f.mEventKind == ee_ui::eventobj::EeUiEventKind::Screen {
                        f.mEventArgs[0] as i64
                    } else {
                        -1
                    }
                } else {
                    -1
                }
            }
            Op::FxSelectCaptured => {
                if c.h == 0 {
                    return Some(0);
                }
                let form = ee_ui::direct::with_fields(ptr(c.h as usize), |r| r.mForm).unwrap_or(null_mut());
                if form.is_null() {
                    return Some(0);
                }
                ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::MouseCaptured, 0, 0) as i64
            }
            #[cfg(not(test))]
            Op::FxSelectDragging => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EEUICSelectUnits*
                i64::from((*crate::screens::ui_objects::select_units_fields(c.h as usize)).mDragging)
            }
            #[cfg(not(test))]
            Op::FxSelectDragX => {
                if c.h == 0 {
                    c.f[0] = 0.0;
                    return Some(0);
                }
                // SAFETY: c.h is a live EEUICSelectUnits*
                c.f[0] = (*crate::screens::ui_objects::select_units_fields(c.h as usize)).mDragEnd.x;
                0
            }
            #[cfg(not(test))]
            Op::FxSelectDragY => {
                if c.h == 0 {
                    c.f[0] = 0.0;
                    return Some(0);
                }
                // SAFETY: c.h is a live EEUICSelectUnits*
                c.f[0] = (*crate::screens::ui_objects::select_units_fields(c.h as usize)).mDragEnd.y;
                0
            }
            #[cfg(test)]
            Op::FxSelectDragging | Op::FxSelectDragX | Op::FxSelectDragY => 0,
            Op::FxViewSide => {
                let r = crate::screens::obj_direct::view_rect();
                c.f[0] = match i[0] {
                    0 => r.left,
                    1 => r.top,
                    2 => r.right,
                    _ => r.bottom,
                };
                0
            }
            #[cfg(not(test))]
            Op::FxNewCenterCamera => {
                // SAFETY: allocates an EEACenterCamera via C++ new
                {
                    crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_CENTER_CAMERA,
                    ) as usize as i64
                }
            }
            #[cfg(test)]
            Op::FxNewCenterCamera => 0,
            #[cfg(not(test))]
            Op::FxCenterCameraAt => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EEACenterCamera* (EEARust); ee_screens_ga_set_location takes EeScreensGaFields*
                crate::screens::game_actions_ffi::ee_screens_ga_set_location(
                    crate::screens::actions::ga_fields(c.h as usize).cast(),
                    i[0] as i32,
                    i[1] as i32,
                );
                0
            }
            #[cfg(test)]
            Op::FxCenterCameraAt => 0,
            Op::FxStatusButtonShows => {
                if c.h == 0 {
                    return Some(0);
                }
                let shown = ee_ui::direct::with_fields(ptr(c.h as usize), |r| r.mDisplayMode == 1).unwrap_or(false);
                // SAFETY: c.h is a live EEUIFMGStatusButton*
                let sb = {
                    &*crate::screens::uit_direct::rec::<crate::screens::main_form_fields::EeScreensStatusButtonFields>(
                        c.h as usize,
                        crate::screens::uit_direct::Rec::StatusButton,
                    )
                };
                i64::from(sb.mIsCommand && sb.mButton == i[0] as u32 && shown)
            }
            Op::FxStatusButtonCenter => {
                if c.h == 0 {
                    c.f[0] = 0.0;
                    return Some(0);
                }
                let r = ee_ui::direct::with_fields(ptr(c.h as usize), |r| r.mRectangle).unwrap_or_default();
                c.f[0] = if i[0] == 0 { (r.left + r.right) * 0.5 } else { (r.top + r.bottom) * 0.5 };
                0
            }
            Op::FxPickUnit => {
                let picker = gc::picker::unit_picker();
                if picker == 0 {
                    return Some(0);
                }
                let pt = [c.f[0], c.f[1]];
                // SAFETY: Rust-owned unit picker
                {
                    gc::picker::ee_gamecpp_picker_pick(picker as *mut c_void, pt.as_ptr(), i[0] as i32, false) as usize
                        as i64
                }
            }
            Op::FxPointUnitOrTile => {
                let screen = Ge2DPoint { x: c.f[0], y: c.f[1] };
                let mut tile: *mut c_void = null_mut();
                let mut out = Ge3DPoint { x: c.f[2], y: c.f[3], z: c.f[4] };
                let ok = gc::utilities::ee_gamecpp_point_unit_or_tile(
                    core::ptr::from_ref(&screen).cast(),
                    &mut tile,
                    core::ptr::from_mut(&mut out).cast(),
                    true,
                );
                c.h2 = tile as usize as u64;
                c.f[2] = out.x;
                c.f[3] = out.y;
                c.f[4] = out.z;
                i64::from(ok)
            }
            Op::FxGoalKind => {
                if c.h == 0 {
                    0
                } else {
                    ee_sim::units::goal_obj::goal_kind_at(c.h as usize) as i64
                }
            }
            // SAFETY: c.h is a live EEUnitGoal*
            Op::FxGoalGatherResource => {
                if c.h == 0 {
                    0
                } else {
                    {
                        ee_units_goal_call(
                            EE_UNITS_GOAL_GATHER_FIELDS,
                            cptr::<EeUnitsGoalBase>(c.h as usize),
                            0,
                            0,
                            null_mut(),
                        )
                    }
                }
            }
            // SAFETY: c.h is a live EEUnitGoal*
            Op::FxGoalPatrolTarget => {
                if c.h == 0 {
                    0
                } else {
                    {
                        ee_units_goal_call(
                            EE_UNITS_GOAL_PATROL_TARGET,
                            cptr::<EeUnitsGoalBase>(c.h as usize),
                            0,
                            0,
                            null_mut(),
                        )
                    }
                }
            }
            // SAFETY: c.h is a live EEUnitGoal*
            Op::FxGoalPatrolGroup => {
                if c.h == 0 {
                    0
                } else {
                    {
                        ee_units_goal_call(
                            EE_UNITS_GOAL_PATROL_GROUP,
                            cptr::<EeUnitsGoalBase>(c.h as usize),
                            0,
                            0,
                            null_mut(),
                        )
                    }
                }
            }
            Op::FxGoalLocationAt => {
                if c.h == 0 {
                    c.f[0] = 0.0;
                    return Some(0);
                }
                let pt: Ge3DPoint = sys::ee_units_location_goal_point(c.h);
                c.f[0] = if i[0] == 0 { pt.x } else { pt.y };
                0
            }
            Op::FxGoalGroundAt => {
                if c.h == 0 {
                    c.f[0] = 0.0;
                    return Some(0);
                }
                let pt: Ge3DPoint = sys::ee_combat_ground_target_point(c.h);
                c.f[0] = if i[0] == 0 { pt.x } else { pt.y };
                0
            }
            Op::FxBuildQueueSize => {
                if c.h == 0 {
                    0
                } else {
                    rec::cx(c.h as usize).mCitizenBuildQueue.len() as i64
                }
            }
            Op::FxBuildQueueAt => {
                if c.h == 0 || i[0] < 0 {
                    return Some(0);
                }
                rec::cx(c.h as usize)
                    .mCitizenBuildQueue
                    .get(i[0] as usize)
                    .copied()
                    .flatten()
                    .map_or(0, |id| rec::unit_handle_opt(Some(id)) as i64)
            }
            Op::FxCalamityClassEnum => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EECalamityClass*
                (*rec::kl_fields(c.h as usize)).mClassEnum as u32 as i64
            }
            Op::FxCalamityClassTarget => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live EECalamityClass*
                let kind = { (*rec::kl_fields(c.h as usize)).mClassEnum };
                #[allow(clippy::unnecessary_cast)]
                let target = ee_sim::tech::calamity_class::ee_calamity_class_target_kind(kind as i32);
                target as i32 as i64
            }
            // ---- WON lobby & GUI walk
            Op::FxLobbyOpen => i64::from(crate::won_glue::ee_app_won_lobby_state(0)),
            Op::FxLobbyShown => i64::from(crate::won_glue::ee_app_won_lobby_state(1)),
            Op::FxLobbyManager => ee_won_wm_default() as usize as i64,
            Op::FxLobbyRootWindow => ee_won_lobby_root_window() as usize as i64,
            Op::FxLobbyPostWork => {
                if let Some(wm) = ee_won_gui::gamewin::made::wm_obj(c.h as isize) {
                    let ev = ee_won_wm_user_event(Some(ee_fixture_lobby_work), 0);
                    wm.call(EeWonWmCall::PostEvent, ev as isize, 1, 0, 0);
                }
                0
            }
            Op::FxWindowRoot => win_parts(c.h as isize).map_or(0, |p| p.root as usize as i64),
            Op::FxManagerModal => ee_won_gui::gamewin::made::wm_obj(c.h as isize).map_or(0, |wm| {
                wm.call(EeWonWmCall::GetField, EeWonWmField::ModalComponent as isize, 0, 0, 0) as usize as i64
            }),
            Op::FxWindowMouse => {
                if c.h == 0 {
                    return Some(0);
                }
                let kind = if i[0] == 0 {
                    INPUT_EVENT_MOUSE_MOVE
                } else if i[0] == 1 {
                    INPUT_EVENT_MOUSE_DOWN
                } else {
                    INPUT_EVENT_MOUSE_UP
                };
                let ev = EeWonWinEvent { kind, x: i[1] as i32, y: i[2] as i32, ..Default::default() };
                // SAFETY: c.h is a live WONAPI::Window*
                ee_won_win_queue_input(ptr(c.h as usize), EeWonWinCall::HandleMouseEvent, &ev);
                0
            }
            Op::FxWindowKeyChar => {
                if c.h == 0 {
                    return Some(0);
                }
                let ev = EeWonWinEvent { kind: INPUT_EVENT_KEY_CHAR, key: i[0] as i32, ..Default::default() };
                // SAFETY: c.h is a live WONAPI::Window*
                ee_won_win_queue_input(ptr(c.h as usize), EeWonWinCall::HandleKeyEvent, &ev);
                0
            }
            // SAFETY: c.h is a live WONAPI::Component*
            Op::FxCompVisible => {
                if c.h == 0 {
                    0
                } else {
                    i64::from(({ comp_members(c.h) }.bits & 1) == 0)
                }
            }
            // SAFETY: c.h is a live WONAPI::Component*
            Op::FxCompControlId => {
                if c.h == 0 {
                    0
                } else {
                    i64::from({ comp_members(c.h) }.control_id)
                }
            }
            // SAFETY: c.h is a live WONAPI::Component*
            Op::FxCompDisabled => {
                if c.h == 0 {
                    0
                } else {
                    i64::from(({ comp_members(c.h) }.bits & 0x80) != 0)
                }
            }
            // SAFETY: c.h is a live WONAPI::Component*
            Op::FxCompWidth => {
                if c.h == 0 {
                    0
                } else {
                    i64::from({ comp_members(c.h) }.bounds.width)
                }
            }
            // SAFETY: c.h is a live WONAPI::Component*
            Op::FxCompHeight => {
                if c.h == 0 {
                    0
                } else {
                    i64::from({ comp_members(c.h) }.bounds.height)
                }
            }
            Op::FxCompLocalToRoot => {
                if c.h == 0 {
                    return Some(0);
                }
                let mut x = c.i[0] as i32;
                let mut y = c.i[1] as i32;
                // SAFETY: c.h is a live WONAPI::Component*
                {
                    ee_won_comp_call(
                        ptr(c.h as usize),
                        Some(ee_won_comp_game_host),
                        EeWonCompCall::LocalToRoot,
                        core::ptr::from_mut(&mut x) as isize,
                        core::ptr::from_mut(&mut y) as isize,
                        0,
                    );
                }
                c.i[0] = (c.i[0] & !0xffff_ffff) | i64::from(x as u32);
                c.i[1] = (c.i[1] & !0xffff_ffff) | i64::from(y as u32);
                0
            }
            Op::FxCompRootWindow => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::Component*
                {
                    ee_won_comp_call(ptr(c.h as usize), Some(ee_won_comp_game_host), EeWonCompCall::RootWindow, 0, 0, 0)
                        as usize as i64
                }
            }
            Op::FxCompNextSibling => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::Component*
                {
                    ee_won_comp_call(
                        ptr(c.h as usize),
                        Some(ee_won_comp_game_host),
                        EeWonCompCall::NextSibling,
                        1,
                        0,
                        0,
                    ) as usize as i64
                }
            }
            Op::FxAsLabel => {
                if c.h != 0 && ee_won_comp_made_is(cptr(c.h as usize), EeWonMadeClass::Label) {
                    c.h as i64
                } else {
                    0
                }
            }
            Op::FxAsButton => {
                if c.h != 0 && ee_won_comp_made_is(cptr(c.h as usize), EeWonMadeClass::Button) {
                    c.h as i64
                } else {
                    0
                }
            }
            Op::FxAsListArea => {
                if c.h != 0 && ee_won_comp_made_is(cptr(c.h as usize), EeWonMadeClass::ListArea) {
                    c.h as i64
                } else {
                    0
                }
            }
            Op::FxAsContainer => {
                if c.h != 0 && ee_won_comp_made_is(cptr(c.h as usize), EeWonMadeClass::Container) {
                    c.h as i64
                } else {
                    0
                }
            }
            Op::FxContainerFront => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::Container*
                let ct = { comp_members(c.h).ct };
                ct_call(ct, EeWonCtCall::GetField, EeWonCtField::FrontChild as isize, 0, 0) as usize as i64
            }
            // SAFETY: c.h is a live Label Component*
            Op::FxLabelHasText => i64::from(c.h != 0 && !ee_won_label_made_text(ptr(c.h as usize)).is_null()),
            Op::FxLabelTextLen => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live Label Component* with a WrappedText
                {
                    let wt = ee_won_label_made_text(ptr(c.h as usize));
                    if wt.is_null() {
                        return Some(0);
                    }
                    let gs = ee_won_wrapt_call(wt, EeWonWbText::Text, 0) as *const c_void;
                    if gs.is_null() {
                        0
                    } else {
                        gstring_units(gs).len() as i64
                    }
                }
            }
            Op::FxLabelTextAt => {
                if c.h == 0 || i[0] < 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live Label Component* with a WrappedText
                {
                    let wt = ee_won_label_made_text(ptr(c.h as usize));
                    if wt.is_null() {
                        return Some(0);
                    }
                    let gs = ee_won_wrapt_call(wt, EeWonWbText::Text, 0) as *const c_void;
                    if gs.is_null() {
                        0
                    } else {
                        gstring_units(gs).get(i[0] as usize).map_or(0, |&ch| i64::from(ch as u16))
                    }
                }
            }
            Op::FxButtonTextLen => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live Button Component*
                {
                    let gs = ee_won_comp_call(
                        ptr(c.h as usize),
                        Some(ee_won_comp_game_host),
                        EeWonCompCall::ButtonText,
                        0,
                        0,
                        0,
                    ) as *const c_void;
                    if gs.is_null() {
                        0
                    } else {
                        gstring_units(gs).len() as i64
                    }
                }
            }
            Op::FxButtonTextAt => {
                if c.h == 0 || i[0] < 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live Button Component*
                {
                    let gs = ee_won_comp_call(
                        ptr(c.h as usize),
                        Some(ee_won_comp_game_host),
                        EeWonCompCall::ButtonText,
                        0,
                        0,
                        0,
                    ) as *const c_void;
                    if gs.is_null() {
                        0
                    } else {
                        gstring_units(gs).get(i[0] as usize).map_or(0, |&ch| i64::from(ch as u16))
                    }
                }
            }
            Op::FxButtonActivate => {
                if c.h != 0 {
                    ee_won_btn_call(ee_won_btn_made(cptr(c.h as usize)), EeWonBtnCall::Click, 0, 0, 0);
                }
                0
            }
            Op::FxListSelItem => ee_won_gui::registry::lookup_arc::<EeWonList>(c.h as usize as isize)
                .map_or(0, |l| l.call(EeWonListCall::SelItem, 0, 0, 0) as usize as i64),
            Op::FxListItemCount => ee_won_gui::registry::lookup_arc::<EeWonList>(c.h as usize as isize)
                .map_or(0, |l| l.call(EeWonListCall::NumItems, 0, 0, 0) as i64),
            Op::FxListItemPos => ee_won_gui::registry::lookup_arc::<EeWonList>(c.h as usize as isize)
                .map_or(0, |l| l.call(EeWonListCall::GetItemPos, c.h2 as usize as isize, 0, 0) as i64),
            Op::FxListSetSel => {
                if let Some(l) = ee_won_gui::registry::lookup_arc::<EeWonList>(c.h as usize as isize) {
                    l.call(EeWonListCall::SetSelItemAt, i[0] as i32 as isize, 1, 0);
                }
                0
            }
            Op::FxLobbyScreenType => i64::from(ee_won_lobby_game_screen_type()),
            Op::FxLobbyOnLan => i64::from(ee_won_lobby_on_lan_screen()),
            Op::FxLobbyOnLogin => i64::from(ee_won_lobby_on_login_screen()),
            // SAFETY: c.h is a live WONAPI::LobbyGame*
            Op::FxGameIsHost => {
                if c.h == 0 {
                    0
                } else {
                    i64::from({ model_get(c.h, EeWonModelField::GameIsHost) } != 0)
                }
            }
            Op::FxGameClientCount => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::LobbyGame*
                {
                    let cl = model_get(c.h, EeWonModelField::GameClients);
                    if cl != 0 {
                        model_call(cl as usize as u64, EeWonModelCall::ListCount) as usize as i64
                    } else {
                        0
                    }
                }
            }
            Op::FxGameAllReady => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::LobbyGame*
                {
                    let cl = model_get(c.h, EeWonModelField::GameClients);
                    i64::from(cl != 0 && model_call(c.h, EeWonModelCall::GameAllReady) != 0)
                }
            }
            // SAFETY: c.h is a live WONAPI::LobbyClient*
            Op::FxClientReady => {
                if c.h == 0 {
                    0
                } else {
                    i64::from({ model_call(c.h, EeWonModelCall::ClientIsReady) } != 0)
                }
            }
            Op::FxGameNameLen => {
                if c.h == 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::LobbyGame*
                {
                    let data = model_get(c.h, EeWonModelField::GameName) as *const c_void;
                    if data.is_null() {
                        0
                    } else {
                        data_units(data).len() as i64
                    }
                }
            }
            Op::FxGameNameAt => {
                if c.h == 0 || i[0] < 0 {
                    return Some(0);
                }
                // SAFETY: c.h is a live WONAPI::LobbyGame*
                {
                    let data = model_get(c.h, EeWonModelField::GameName) as *const c_void;
                    if data.is_null() {
                        0
                    } else {
                        data_units(data).get(i[0] as usize).map_or(0, |&ch| i64::from(ch as u16))
                    }
                }
            }
            _ => return None,
        }
    };
    Some(r)
}

/// Direct Rust answers for [`EeSimDriverSim`] cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sim`.
pub fn sim_direct(op: EeSimDriverSim, p: usize, a: &[i64; 6], _f: &[f32; 4]) -> Option<i64> {
    use gc::records as rec;
    use EeSimDriverSim as O;

    let r = unsafe {
        match op {
            O::EditorForm => {
                if gc::globals::get!(gUIManager).is_null() {
                    0
                } else {
                    rec::ui_manager().mScenarioEditorForm as usize as i64
                }
            }
            O::ScreenEventOf => {
                if p != 0 && rec::ui_event(p).mEventKind == ee_ui::eventobj::EeUiEventKind::Screen {
                    p as i64
                } else {
                    0
                }
            }
            O::ScreenEventCode => {
                if p == 0 {
                    return Some(0);
                }
                rec::ui_event(p).mEventArgs[0] as i64
            }
            O::PhysicsRandom => {
                let phys = gc::globals::get!(gPhysics) as *mut crate::physics::EePhysicsObject;
                if !phys.is_null() {
                    // SAFETY: phys is live
                    core::ptr::addr_of_mut!((*phys).random) as usize as i64
                } else {
                    0
                }
            }
            O::MiniMapSnapshot => {
                let mm = gc::globals::get!(gMiniMap) as *const crate::rts::minimap::EeRtsMiniMapFields;
                if !mm.is_null() {
                    // SAFETY: gMiniMap is live
                    {
                        crate::app::world_capture::ee_app_capture_minimap_snapshot(
                            (*mm).mRust.cast(),
                            (*mm).mPixels,
                            (*mm).mPixelsPerRow,
                        );
                    }
                }
                0
            }
            O::DmPhysLastOos => {
                let phys = gc::globals::get!(gPhysics) as *const crate::physics::EePhysicsObject;
                if phys.is_null() {
                    0
                } else {
                    // SAFETY: gPhysics is live
                    (*phys).members.mLastOutOfSynchChecksum as i64
                }
            }
            O::DmPhysSetLastOos => {
                let phys = gc::globals::get!(gPhysics) as *mut crate::physics::EePhysicsObject;
                if !phys.is_null() {
                    // SAFETY: gPhysics is live
                    (*phys).members.mLastOutOfSynchChecksum = a[0] as u32;
                }
                0
            }
            O::DmPhysInputs => {
                let phys = gc::globals::get!(gPhysics) as *const crate::physics::EePhysicsObject;
                if phys.is_null() {
                    0
                } else {
                    // SAFETY: gPhysics is live
                    (*phys).members.mInputMessagesProcessed as i64
                }
            }
            O::DmTownHullCount => {
                if p == 0 {
                    return Some(0);
                }
                let pts =
                    ee_sim::astar::area::ee_astar_area_hull_points(&*cptr::<ee_sim::astar::area::EeAStarAreaRecord>(p));
                pts.len() as u32 as i64
            }
            O::DmTownHullX => {
                if p == 0 || a[0] < 0 {
                    return Some(0);
                }
                let pts =
                    ee_sim::astar::area::ee_astar_area_hull_points(&*cptr::<ee_sim::astar::area::EeAStarAreaRecord>(p));
                pts.get(a[0] as u32 as usize).map_or(0, |pt| pt.x as i64)
            }
            O::DmTownHullY => {
                if p == 0 || a[0] < 0 {
                    return Some(0);
                }
                let pts =
                    ee_sim::astar::area::ee_astar_area_hull_points(&*cptr::<ee_sim::astar::area::EeAStarAreaRecord>(p));
                pts.get(a[0] as u32 as usize).map_or(0, |pt| pt.y as i64)
            }
            O::DmCxCommand => {
                if p == 0 {
                    return Some(-1);
                }
                let cmd = ee_sim::ids::ActionHandle::opt_raw(rec::cx(p).mCommand) as *const u32;
                if !cmd.is_null() {
                    // SAFETY: cmd is a live EEUnitAction* (first field mType: u32)
                    *cmd as i32 as i64
                } else {
                    -1
                }
            }
            O::DmCxAffectingUnitId => {
                if p == 0 || a[0] < 0 {
                    return Some(0);
                }
                let list = &rec::cx(p).mAffectingAreaEffects;
                if (a[0] as usize) >= list.mCount || list.mItems.is_null() {
                    return Some(0);
                }
                // SAFETY: bounds checked above
                let ae = { *list.mItems.add(a[0] as usize) } as *const ee_sim::world::heads::AreaEffectHead;
                if ae.is_null() {
                    return Some(0);
                }
                // SAFETY: ae is a live Rust-owned EEAreaEffect
                let u = { (*ae).fields.mUnit } as usize;
                if u != 0 {
                    rec::rts(u).mUnitID as i64
                } else {
                    0
                }
            }
            O::PlayerSetStance => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                let has_map = !rec::g_rts().mMap.is_null();
                let refs = ee_sim::units::player::ee_units_player_refs(cptr(p));
                // SAFETY: p and a[0] are live EEPlayer*
                {
                    ee_sim::units::player_diplomacy::ee_units_player_diplomacy(
                        &refs,
                        0,
                        ptr(a[0] as usize),
                        0,
                        has_map,
                    );
                }
                0
            }
            O::ClassStep => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                let pm = rec::uc_links(p).mPhysicsModel.as_ptr().cast::<i32>();
                if pm.is_null() {
                    return Some(0);
                }
                // SAFETY: pm is a live EEPhysicsModel* (mKind is its first field) and a[0] is a live EEComplexUnit*
                sys::ee_units_pm_step0(*pm, ptr(a[0] as usize));
                0
            }
            O::GroupCommandSweep => {
                sys::ee_units_group_command_sweep();
                0
            }
            O::DmCxAeCount => {
                if p == 0 {
                    0
                } else {
                    rec::cx(p).mAreaEffects.mCount as i64
                }
            }
            O::DmCxAffectingCount => {
                if p == 0 {
                    0
                } else {
                    rec::cx(p).mAffectingAreaEffects.mCount as i64
                }
            }
            O::DmCalClass => {
                if p == 0 {
                    return Some(-1);
                }
                let cl = rec::cal_links(p).mClass as usize;
                if cl != 0 {
                    // SAFETY: cl is a live EECalamityClass*
                    (*rec::kl_fields(cl)).mClassEnum as i64
                } else {
                    -1
                }
            }
            O::DmCalTileX => {
                if p == 0 {
                    0
                } else {
                    rec::cal_tile(p)[0] as i64
                }
            }
            O::DmCalTileY => {
                if p == 0 {
                    0
                } else {
                    rec::cal_tile(p)[1] as i64
                }
            }
            O::DmMapRegions => {
                let m = rec::g_rts().mMap as usize;
                if m != 0 {
                    // SAFETY: m is the live EEMap*
                    crate::rts::map::map_ref(m).unit_regions_handle() as i64
                } else {
                    0
                }
            }
            O::PlayerAddPendingUnits => {
                if p != 0 {
                    gc::h(gc::O::PlAddPendingUnits, p, &[0, 1]);
                }
                0
            }
            O::SetScenarioDialogs => {
                gc::globals::set!(gScenarioSimDialogs, a[0] != 0);
                0
            }
            O::ComplexSetLocation => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEComplexUnit*, a[0] is a live GETransformation*
                {
                    gc::gameops_direct::pw_cx_set_placement(
                        p,
                        &*(a[0] as *const ee_base::math::types::GeTransformation),
                    );
                }
                0
            }
            O::DialogShowing => {
                let sm = rec::g_fields().mScenarioManager as usize;
                i64::from(
                    gc::globals::get!(gScenarioSimDialogs) && sm != 0 && {
                        (*(sm as *const ee_sim::scenario::manager::EeScenarioManagerFields)).mIsShowingDialog
                    },
                )
            }
            O::DmCxWpCount => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEComplexUnit*
                (*(cptr::<ee_sim::world::unit::Unit>(p))).waypoints.as_deref().map_or(0, |wp| wp.len() as i64)
            }
            O::DmCxFrame => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEComplexUnit*
                (*(cptr::<ee_sim::world::unit::Unit>(p))).physical_model.frame as i64
            }
            O::DmCxQueues => {
                if p == 0 {
                    0
                } else {
                    ee_sim::units::goals::unit_queues(p as u64).len() as i32 as i64
                }
            }
            O::DmCxQueueSize => {
                if p == 0 || a[0] < 0 {
                    return Some(0);
                }
                let queues = ee_sim::units::goals::unit_queues(p as u64);
                let Some(&q) = queues.get(a[0] as usize) else {
                    return Some(0);
                };
                // SAFETY: live goal queue
                (*q).len() as i64
            }
            O::DmCxGoal => {
                if p == 0 || a[0] < 0 || a[1] < 0 {
                    return Some(0);
                }
                let queues = ee_sim::units::goals::unit_queues(p as u64);
                let Some(&q) = queues.get(a[0] as usize) else {
                    return Some(0);
                };
                // SAFETY: live goal queue and valid index
                (*q).goal(a[1] as usize).unwrap_or(0) as i64
            }
            O::DmGoalDump => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEUnitGoal*, a[0] is a live FILE*
                gc::unit_ai_host::ee_gamecpp_goal_dump(cptr::<EeUnitsGoalBase>(p), ptr(a[0] as usize));
                0
            }
            O::DmCxContactHead => {
                if p == 0 {
                    return Some(0);
                }
                ee_sim::world::unit::contact_cursor::first_of(p as u64) as i64
            }
            O::DmNodeNext => {
                if p == 0 {
                    return Some(0);
                }
                ee_sim::world::unit::contact_cursor::next(p as u64) as i64
            }
            O::DmNodeUnitId => {
                if p == 0 {
                    return Some(0);
                }
                let u = ee_sim::world::unit::contact_cursor::data(p as u64) as usize;
                if u != 0 {
                    rec::rts(u).mUnitID as u32 as i64
                } else {
                    0
                }
            }
            O::FormShellOf => form_shell_of(p),
            O::DmUnitSize => core::mem::offset_of!(ee_sim::world::unit::Unit, complex) as i64,
            O::DmCxSize => {
                (core::mem::offset_of!(ee_sim::world::unit::Unit, physical_model)
                    + core::mem::size_of::<ee_sim::world::unit::UnitPhysicalModel>()) as i64
            }
            _ => return None,
        }
    };
    Some(r)
}

/// Direct Rust answers for [`EeSimDriverSim`] float cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sim_float`.
pub fn sim_direct_float(op: EeSimDriverSim, p: usize, a: &[i64; 6]) -> Option<f64> {
    use gc::records as rec;
    use EeSimDriverSim as O;

    Some(unsafe {
        match op {
            O::DmCxAeX => {
                if p == 0 || a[0] < 0 {
                    return Some(0.0);
                }
                let list = &rec::cx(p).mAreaEffects;
                if (a[0] as usize) >= list.mCount || list.mItems.is_null() {
                    return Some(0.0);
                }
                // SAFETY: bounds checked above
                let ae = { *list.mItems.add(a[0] as usize) } as *const ee_sim::world::heads::AreaEffectHead;
                if ae.is_null() {
                    0.0
                } else {
                    // SAFETY: ae is a live Rust-owned EEAreaEffect
                    f64::from((*ae).fields.mLocation.x)
                }
            }
            O::DmCxAeY => {
                if p == 0 || a[0] < 0 {
                    return Some(0.0);
                }
                let list = &rec::cx(p).mAreaEffects;
                if (a[0] as usize) >= list.mCount || list.mItems.is_null() {
                    return Some(0.0);
                }
                // SAFETY: bounds checked above
                let ae = { *list.mItems.add(a[0] as usize) } as *const ee_sim::world::heads::AreaEffectHead;
                if ae.is_null() {
                    0.0
                } else {
                    // SAFETY: ae is a live Rust-owned EEAreaEffect
                    f64::from((*ae).fields.mLocation.y)
                }
            }
            O::DmCxWpX | O::DmCxWpY | O::DmCxWpZ | O::DmCxWpDistance | O::DmCxWpStart => {
                if p == 0 || a[0] < 0 {
                    return Some(0.0);
                }
                // SAFETY: p is a live EEComplexUnit*; list is checked via Option and indexed with `.get`
                let Some(wp) = ({
                    (*(cptr::<ee_sim::world::unit::Unit>(p)))
                        .waypoints
                        .as_deref()
                        .and_then(|list| list.get(a[0] as usize))
                }) else {
                    return Some(0.0);
                };
                f64::from(match op {
                    O::DmCxWpX => wp.location[0],
                    O::DmCxWpY => wp.location[1],
                    O::DmCxWpZ => wp.location[2],
                    O::DmCxWpDistance => wp.distance,
                    _ => wp.start_distance,
                })
            }
            _ => return None,
        }
    })
}

/// `EEUIShell::Of(UIForm*)`: `EEUIShell` base subobject of `EEUIShellForm` (`UIForm` is 1 pointer).
fn form_shell_of(p: usize) -> i64 {
    if p == 0 {
        return 0;
    }
    let Some(f) = ee_ui::direct::form(ptr(p)) else {
        return 0;
    };
    if ee_ui::formobj::ee_ui_form_kind(&f) == ee_ui::formobj::EeUiFormKind::Shell {
        (p + core::mem::size_of::<usize>()) as i64
    } else {
        0
    }
}

/// `EEFixtureFormTypeName`: MSVC `typeid(...).name()` for a `UIForm*`.
fn form_type_name(p: usize) -> &'static str {
    use ee_ui::formobj::{ee_ui_form_kind, EeUiFormKind};
    let Some(f) = ee_ui::direct::form(ptr(p)) else {
        return "class UIForm";
    };
    match ee_ui_form_kind(&f) {
        EeUiFormKind::MainGame => "class EEUIFMainGame",
        EeUiFormKind::ScenarioEditor => "class EEUIFScenarioEditor",
        EeUiFormKind::Shell => "class EEUIShellForm",
        _ => "class UIForm",
    }
}

/// Direct Rust answers for [`EeSimDriverSim`] text cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sim_text`.
pub fn sim_direct_text(op: EeSimDriverSim, p: usize) -> Option<String> {
    match op {
        EeSimDriverSim::FormTypeName => Some(form_type_name(p).to_string()),
        #[cfg(not(test))]
        EeSimDriverSim::ShellKindName => {
            if p == 0 {
                return Some(String::new());
            }
            // SAFETY: p is a live EEUIShell* (first field mState)
            let state = unsafe { *(p as *const *const c_void) };
            if state.is_null() {
                return Some(String::new());
            }
            // SAFETY: state is the shell's Rust state
            let s = unsafe { crate::screens::shells_ffi::ee_screens_shell_name(state.cast()) };
            Some(if s.is_null() {
                String::new()
            } else {
                // SAFETY: static C string returned by ee_screens_shell_name
                unsafe { std::ffi::CStr::from_ptr(s) }.to_string_lossy().into_owned()
            })
        }
        _ => {
            let _ = p;
            None
        }
    }
}

/// Direct Rust answers for [`EeSimDriverSed`] cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sed`.
pub fn sed_direct(op: EeSimDriverSed, p: usize, a: &[i64; 6], f: &[f32; 4], s: Option<&[u8]>) -> Option<i64> {
    use ee_sim::units::ghost_more::EE_UNITS_GHOST_M_DO_SET_FARM_SLOT_TILE;
    use gc::records as rec;
    use EeSimDriverSed as O;

    let r = unsafe {
        match op {
            O::TriggerStoring => i64::from(gc::globals::get!(gB4C3220)),
            O::ControlType => {
                let fields = ee_ui::direct::fields(ptr(p));
                if fields.is_null() {
                    0
                } else {
                    // SAFETY: fields is a live UIControl's EeUiControlFields
                    ee_ui::controlobj::ee_ui_control_type(fields) as i64
                }
            }
            O::ControlBgColor => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                let rh = ee_ui::direct::with_fields(ptr(p), |r| r.mBgRhombus).unwrap_or(null_mut());
                // SAFETY: rh is a live GERhombus* (plain EeGePrim), a[0] is a writable GEColor*
                if !rh.is_null() {
                    {
                        let prim = ee_render::ge::cppobj::plain::<ee_render::ge::prim::EeGePrim>(rh as usize);
                        let out = ptr(a[0] as usize);
                        ee_render::ge::prim::ee_ge_prim_vertices4(
                            prim,
                            ee_render::ge::bmpobj::EeGeBmpOp::VertexGetColor,
                            out,
                            out,
                            out,
                            out,
                        );
                    }
                }
                0
            }
            O::RadioCheck => {
                let fields = ee_ui::direct::fields(ptr(p));
                // SAFETY: p is a live UIRadioButton*
                let handled = !fields.is_null() && {
                    ee_ui::controlobj::ee_ui_control_kind_virt(
                        fields,
                        ptr(p),
                        ee_ui::controlobj::EeUiControlSlot::Check,
                        0,
                    )
                };
                if !handled {
                    ee_ui::direct::button_call(ptr(p), ee_ui::buttonobj::EeUiButtonCall::RadioCheck, 0, 0);
                }
                0
            }
            O::ButtonUp => {
                ee_ui::ctlslots::slot_of(ptr(p), ee_ui::controlobj::EeUiControlSlot::ButtonUp, 0, 0, &[0.0; 4]);
                0
            }
            O::ComboChange => {
                let fields = ee_ui::direct::fields(ptr(p));
                // SAFETY: p is a live UIComboBox*
                let handled = !fields.is_null() && {
                    ee_ui::controlobj::ee_ui_control_kind_virt(
                        fields,
                        ptr(p),
                        ee_ui::controlobj::EeUiControlSlot::ChangeSelection,
                        0,
                    )
                };
                if !handled {
                    ee_ui::direct::combo_call(ptr(p), ee_ui::comboobj::EeUiComboCall::ChangeSelection, 0, 0);
                }
                0
            }
            #[cfg(not(test))]
            O::FileComboSelect => {
                if p == 0 {
                    return Some(0);
                }
                let mut w = ee_base::ustring::EeUWideStringObj::from_bytes(s.unwrap_or(&[]));
                // SAFETY: p is a live UIControl*
                let res = {
                    crate::screens::shells_ffi::ee_screens_shell_op_at(
                        cptr(p),
                        crate::screens::shells_files::EE_SCREENS_SKOP_FILE_SELECT,
                        core::ptr::from_ref(&w) as i64,
                        0,
                        null_mut(),
                    )
                };
                // SAFETY: freeing our temporary UWideString
                w.free();
                res
            }
            O::ListCopyData => ee_ui::ctlslots::slot_long(ptr(p), ee_ui::controlobj::EeUiControlSlot::CopyData) as i64,
            O::EditSetText => {
                let mut buf = s.unwrap_or(&[]).to_vec();
                buf.push(0);
                ee_ui::direct::edit_call(ptr(p), ee_ui::editobj::EeUiEditCall::SetText, buf.as_ptr() as isize, 0);
                0
            }
            O::EditSetNumber => {
                if let Some(e) = ee_ui::direct::get_ref::<ee_ui::editobj::EeUiEdit>(ee_ui::direct::Kind::Edit, ptr(p)) {
                    ee_ui::editobj::ee_ui_edit_set_number(&e, a[0] as u32);
                }
                0
            }
            O::EdgeScrollEdges => {
                if p == 0 {
                    0
                } else {
                    (p + core::mem::size_of::<crate::screens::actions::RustAction>()
                        + core::mem::size_of::<Ge2DPoint>()) as i64
                }
            }
            O::ClickSetMessage => {
                if p != 0 {
                    // SAFETY: p is a live EEARust*
                    (*crate::screens::actions::ga_fields(p)).mMessage = ptr(a[0] as usize);
                }
                0
            }
            #[cfg(not(test))]
            O::LassoSelectInRectangle => {
                if p == 0 {
                    return Some(0);
                }
                let r = ee_base::math::types::GeRectangle { bottom: f[3], left: f[0], right: f[2], top: f[1] };
                // SAFETY: p is a live EESEALasso*
                {
                    crate::screens::game_actions_ffi::ee_screens_ga_select_in_rectangle(
                        crate::screens::actions::ga_fields(p).cast(),
                        core::ptr::from_ref(&r).cast::<c_void>(),
                    );
                }
                0
            }
            O::SpecFOpen => {
                if p == 0 {
                    return Some(0);
                }
                let mode = std::ffi::CString::new(s.unwrap_or(&[])).unwrap_or_default();
                ee_base::fs::CppFile(ptr(p)).as_file_mut().fopen(&mode) as i64
            }
            O::SpecGets => {
                if p == 0 || a[0] == 0 || a[1] <= 0 {
                    return Some(0);
                }
                extern "C" {
                    fn fgets(
                        s: *mut std::ffi::c_char,
                        n: core::ffi::c_int,
                        stream: *mut c_void,
                    ) -> *mut std::ffi::c_char;
                }
                // SAFETY: p is a live open FSFileSpec*, a[0] is buffer of size a[1]
                {
                    let fp = (*(cptr::<ee_base::fs::spec::EeFsSpec>(p))).stream;
                    if fp.is_null() {
                        0
                    } else {
                        fgets(a[0] as *mut std::ffi::c_char, a[1] as core::ffi::c_int, fp) as usize as i64
                    }
                }
            }
            O::SpecPuts => {
                if p == 0 {
                    return Some(0);
                }
                extern "C" {
                    fn fputs(s: *const std::ffi::c_char, stream: *mut c_void) -> core::ffi::c_int;
                }
                let mut buf = s.unwrap_or(&[]).to_vec();
                buf.push(0);
                // SAFETY: p is a live open FSFileSpec*, buf is NUL-terminated
                {
                    let fp = (*(cptr::<ee_base::fs::spec::EeFsSpec>(p))).stream;
                    if !fp.is_null() {
                        fputs(buf.as_ptr().cast(), fp);
                    }
                }
                0
            }
            O::UiFormShellOf => form_shell_of(p),
            O::CivListReset => {
                ee_ui::direct::list_call(ptr(p), ee_ui::listobj::EeUiListCall::ChangeSelectionIndex, 0, 0);
                0
            }
            O::ListAutoSelect => i64::from(
                ee_ui::direct::list_call(ptr(p), ee_ui::listobj::EeUiListCall::AutoSelect, 0, 0).unwrap_or(0) != 0,
            ),
            O::ListSelectionIndex => {
                ee_ui::direct::list_call(ptr(p), ee_ui::listobj::EeUiListCall::SelectionIndex, 0, 0).unwrap_or(0) as u32
                    as i64
            }
            O::ListCopiedHasSelection => i64::from(
                ee_ui::direct::list_call(ptr(p), ee_ui::listobj::EeUiListCall::CopiedHasSelection, 0, 0).unwrap_or(0)
                    != 0,
            ),
            O::ListDrawCount => ee_ui::direct::list_call(ptr(p), ee_ui::listobj::EeUiListCall::DrawCount, 0, 0)
                .unwrap_or(0) as u32 as i64,
            O::TextFgColor => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live GEText*
                {
                    ee_render::ge::smallobj::ee_ge_text_color(
                        ee_render::ge::cppobj::plain::<ee_render::ge::smallobj::EeGeText>(p),
                        true,
                    ) as usize as i64
                }
            }
            O::TextIsTransparent => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live GEText*
                i64::from({
                    ee_render::ge::smallobj::ee_ge_text_transparent(ee_render::ge::cppobj::plain::<
                        ee_render::ge::smallobj::EeGeText,
                    >(p))
                })
            }
            O::TextFont => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live GEText*
                {
                    ee_render::ge::smallobj::ee_ge_text_font(ee_render::ge::cppobj::plain::<
                        ee_render::ge::smallobj::EeGeText,
                    >(p)) as usize as i64
                }
            }
            O::FontHeight => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live GEFont* (UReferenceCounter base -> counted)
                {
                    ee_render::ge::smallobj::ee_ge_font_value(
                        ee_render::ge::cppobj::counted::<ee_render::ge::smallobj::EeGeFont>(p),
                        ee_render::ge::smallobj::EeGeFontValue::Height,
                    ) as i64
                }
            }
            O::GeBitmapCorners => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live GEBitmap*, a[0] is four GEColor ([f32; 3]) values
                {
                    let bmp = ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(p);
                    let out = a[0] as *mut [f32; 3];
                    ee_render::ge::bmpobj::ee_ge_bmp_quad(
                        bmp,
                        ee_render::ge::bmpobj::EeGeBmpQuadCall::Colors,
                        out.cast(),
                        out.add(1).cast(),
                        out.add(2).cast(),
                        out.add(3).cast(),
                    );
                }
                0
            }
            O::GeBitmapTexture => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live GEBitmap*
                {
                    let bmp = ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(p);
                    ee_render::ge::bmpobj::ee_ge_bmp_texture(bmp, 0) as usize as i64
                }
            }
            #[cfg(not(test))]
            O::PostAction => {
                crate::screens::actions_ffi::ee_screens_actions_post(ptr(p));
                0
            }
            #[cfg(test)]
            O::PostAction => 0,
            O::ViewportRect => {
                // SAFETY: gViewport is process-wide static storage
                {
                    let v = core::ptr::addr_of!(gc::global_objects::gViewport)
                        as *const ee_render::geval::viewport::GeViewport;
                    core::ptr::addr_of!((*v).view_rectangle) as usize as i64
                }
            }
            O::GhostSetPosition => {
                if p == 0 {
                    return Some(0);
                }
                let off = core::mem::size_of_val(rec::ghost(p));
                // SAFETY: p is a live EEGhostUnit*; mTransformation immediately follows EeUnitsGhostFields
                {
                    let t = (p + off) as *mut ee_base::math::types::GeTransformation;
                    (*t).m[0][3] = f[0];
                    (*t).m[1][3] = f[1];
                    (*t).m[2][3] = f[2];
                }
                0
            }
            O::GhostSetTransformation => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                let off = core::mem::size_of_val(rec::ghost(p));
                // SAFETY: p is a live EEGhostUnit*, a[0] is a live GETransformation*
                {
                    let t = (p + off) as *mut ee_base::math::types::GeTransformation;
                    *t = *(a[0] as *const ee_base::math::types::GeTransformation);
                }
                0
            }
            O::SpecNew => ee_base::fs::path_obj::spec_object_new() as usize as i64,
            O::SpecSetDirectoryStartup => {
                if p == 0 {
                    return Some(0);
                }
                use ee_base::ustring::ee_ustring_startup_path;
                let sub = s.unwrap_or(&[]);
                // SAFETY: p is a live FSFileSpec*
                {
                    let dir = &mut (*(ptr::<ee_base::fs::spec::EeFsSpec>(p))).directory;
                    dir.assign(&*ee_ustring_startup_path(true));
                    dir.append_bytes(sub);
                }
                0
            }
            O::SpecSetFile => {
                if p != 0 {
                    gc::server_direct::file_set_file(p, s.unwrap_or(&[]));
                }
                0
            }
            O::SpecOpenWrite => {
                if p == 0 {
                    0
                } else {
                    ee_base::fs::CppFile(ptr(p)).open(2) as i64
                }
            }
            O::SpecWrite => {
                if p == 0 || a[0] == 0 || a[2] == 0 {
                    return Some(0);
                }
                let len = a[1] as u32 as usize;
                let data = if len == 0 { &[] } else { core::slice::from_raw_parts(a[0] as *const u8, len) };
                let (status, written) = ee_base::fs::CppFile(ptr(p)).as_file_mut().write_bytes(data);
                *(a[2] as *mut u32) = written;
                status as i64
            }
            #[cfg(not(test))]
            O::CivTimer => crate::screens::civ_whole_ffi::ee_screens_cb_timer_expired() as i64,
            #[cfg(not(test))]
            O::CivSave => {
                let bytes = s.unwrap_or(&[]);
                // SAFETY: valid UTF-8 slice
                {
                    crate::screens::civ_whole_ffi::ee_screens_cb_save_civilization(
                        bytes.as_ptr(),
                        bytes.len(),
                        a[0] != 0,
                    ) as i64
                }
            }
            #[cfg(not(test))]
            O::ShellOp => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live UIControl*
                {
                    crate::screens::shells_ffi::ee_screens_shell_op_at(cptr(p), a[0] as u32, a[1], a[2], null_mut())
                }
            }
            #[cfg(not(test))]
            O::ShellOf => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live UIControl*
                crate::screens::ui_make::ee_screens_shell_of_control(ptr(p)) as usize as i64
            }
            O::ProcessEvent => {
                if p == 0 || gc::globals::get!(gUIManager).is_null() {
                    return Some(0);
                }
                // SAFETY: p is a live UIEvent*, a[0] is a UIControl* or NULL
                {
                    ee_ui::eventobj::ee_ui_event_process(
                        rec::ui_event(p),
                        rec::ui_manager().mScenarioEditorForm,
                        ptr(a[0] as usize),
                    ) as i64
                }
            }
            O::ProcessEventOn => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live UIEvent*, a[0] is UIForm*, a[1] is UIControl*
                {
                    ee_ui::eventobj::ee_ui_event_process(rec::ui_event(p), ptr(a[0] as usize), ptr(a[1] as usize))
                        as i64
                }
            }
            O::C12DoneNew => {
                ee_ui::eventobj::event_new(ee_ui::eventobj::EeUiEventKind::SimEditorDone, p, 0, 0) as usize as i64
            }
            O::MouseSetPosition => {
                if !gc::globals::get!(gMouse).is_null() {
                    rec::g_mouse_rts().mPosition = Ge2DPoint { x: f[0], y: f[1] };
                }
                0
            }
            O::MapTile | O::MapGetTile => {
                gc::map::map_tile(gc::map::world_map(), a[0] as i32 as i64, a[1] as i32 as i64) as i64
            }
            O::OptionsPlayerColor => {
                let slot = gc::global_objects::opt_slot(rec::world_options_ptr(rec::g_world()), a[0] as u32)
                    as *const crate::app::game_options::EeAppOptionsPlayerFields;
                if slot.is_null() {
                    0
                } else {
                    // SAFETY: slot is a valid player slot in gWorld.mGameOptions
                    (*slot).mColor as i64
                }
            }
            O::OptionsPlayerB36 => {
                let slot = gc::global_objects::opt_slot(rec::world_options_ptr(rec::g_world()), a[0] as u32)
                    as *const crate::app::game_options::EeAppOptionsPlayerFields;
                if slot.is_null() {
                    0
                } else {
                    // SAFETY: slot is a valid player slot in gWorld.mGameOptions
                    i64::from((*slot).mB36)
                }
            }
            O::GhostsChanged => {
                gc::globals::set!(gGhostUnitsChanged, true);
                0
            }
            O::GhostCreate => {
                if a[1] < 0 || (a[1] as usize) >= 17 {
                    return Some(0);
                }
                let pl = rec::g_player(a[1] as usize) as *mut c_void;
                // SAFETY: pl is gWorld.mPlayers[a[1]]
                sys::ee_units_ghost_create(a[0] as i32 as i64, pl, f[2], 0);
                0
            }
            O::GhostLocationToTile => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEGhostUnit*
                let g = { &mut *rec::ghost_fields(p) };
                let at = Ge3DPoint { x: f[0], y: f[1], z: f[2] };
                // SAFETY: g is live and at/mTileX/mTileY are valid pointers
                {
                    sys::ee_units_uck_dispatch(
                        ee_sim::units::cls_dispatch::EE_UNITS_BODY_LOCATION_TO_TILE,
                        g.mUnitClass.cast(),
                        null_mut(),
                        core::ptr::from_ref(&at) as u64,
                        &mut g.mTileX as *mut i32 as i64,
                        &mut g.mTileY as *mut i32 as i64,
                        null_mut(),
                    );
                }
                0
            }
            O::PaintSetArea => {
                #[cfg(not(test))]
                {
                    if p == 0 {
                        0
                    } else {
                        crate::screens::ui14a_direct::sh_paint_area(
                            p,
                            a[0] as i32,
                            a[1] as i32,
                            a[2] as i32,
                            a[3] as i32,
                        )
                    }
                }
                #[cfg(test)]
                0
            }
            // SAFETY: p is a live EEPlayer*
            O::PlayerResourceCap => {
                if p == 0 || a[0] < 0 || (a[0] as usize) >= 7 {
                    0
                } else {
                    (*rec::pl_saved(p)).mResourceCaps[a[0] as usize] as i64
                }
            }
            // SAFETY: p is a live EEPlayer*
            O::PlayerEnemy => {
                if p == 0 || a[0] < 0 || (a[0] as usize) >= 17 {
                    0
                } else {
                    (*rec::pl_saved(p)).mEnemies[a[0] as usize] as i32 as i64
                }
            }
            O::GhostUnitType => {
                if p == 0 {
                    return Some(0);
                }
                let uc = rec::ghost(p).mUnitClass as usize;
                if uc == 0 {
                    0
                } else {
                    rec::uc(uc).mUnitType as i32 as i64
                }
            }
            O::GhostTileSize => {
                if p == 0 {
                    return Some(0);
                }
                let uc = rec::ghost(p).mUnitClass as usize;
                if uc == 0 {
                    0
                } else {
                    rec::uc(uc).mTileSize as i64
                }
            }
            O::GhostSetFarmSlot => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEGhostUnit*
                {
                    sys::ee_units_ghost_more(
                        EE_UNITS_GHOST_M_DO_SET_FARM_SLOT_TILE,
                        ptr(p),
                        null_mut(),
                        i64::from(a[0] as i32),
                        0,
                    );
                }
                0
            }
            O::FormRust => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct SeEditorForm {
                    _ui_form: *mut ee_ui::formobj::EeUiForm,
                    _civ: ee_sim::units::player_civ::EeGameCivFields,
                    rust: *mut c_void,
                }
                // SAFETY: p is a live EEUIFScenarioEditor*
                (*(cptr::<SeEditorForm>(p))).rust as usize as i64
            }
            O::EditorCivilization => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct SeEditorForm {
                    _ui_form: *mut ee_ui::formobj::EeUiForm,
                    civ: ee_sim::units::player_civ::EeGameCivFields,
                    _rust: *mut c_void,
                }
                // SAFETY: p is a live EEUIFScenarioEditor*
                core::ptr::addr_of!((*(cptr::<SeEditorForm>(p))).civ) as usize as i64
            }
            O::SelectedUnit | O::SelectedUnitId => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct SeEditorForm {
                    _ui_form: *mut ee_ui::formobj::EeUiForm,
                    _civ: ee_sim::units::player_civ::EeGameCivFields,
                    rust: *mut c_void,
                }
                // SAFETY: p is a live EEUIFScenarioEditor*
                let id = {
                    crate::sim_driver::sed_host::ee_screens_sefm_selected(
                        (*(cptr::<SeEditorForm>(p))).rust,
                        a[0] as u32 as isize,
                    )
                };
                let unit = crate::rts::units::ee_rts_unit_resolve(id) as usize;
                if op == O::SelectedUnit {
                    unit as i64
                } else if unit == 0 {
                    0
                } else {
                    rec::rts(unit).mUnitID as i64
                }
            }
            O::FormSetLoadText => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct SeEditorForm {
                    _ui_form: *mut ee_ui::formobj::EeUiForm,
                    _civ: ee_sim::units::player_civ::EeGameCivFields,
                    rust: *mut c_void,
                }
                let mut w = ee_base::ustring::EeUWideStringObj::from_bytes(s.unwrap_or(&[]));
                // SAFETY: w is live; p is a live EEUIFScenarioEditor*
                {
                    let non_empty = i32::from(w.length() > 0);
                    crate::sim_driver::sed_host::ee_screens_sefm_call(
                        (*(cptr::<SeEditorForm>(p))).rust,
                        crate::screens::editor_form::EE_SCREENS_SEFM_SET_LOAD_TEXT,
                        non_empty,
                        core::ptr::from_mut(&mut w).cast::<c_void>(),
                        core::ptr::null(),
                    );
                    w.free();
                }
                0
            }
            O::ComboTextLabel => {
                ee_ui::direct::combo_call(ptr(p), ee_ui::comboobj::EeUiComboCall::Part, 4, 0).unwrap_or(0) as i64
            }
            O::ListGeText => {
                if p == 0 {
                    0
                } else {
                    // SAFETY: p is a live UILBString* (ee_ui::lle_make::RustLBString layout)
                    (*(cptr::<ee_ui::lle_make::RustLBString>(p))).text as usize as i64
                }
            }
            O::ListDataEquals => {
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(0);
                };
                // SAFETY: list is a live UILBString's EeUiList; line is a live UWideString* or null
                let line = ee_ui::listobj::ee_ui_list_line(&list, 0, a[0] as u32 as usize)
                    as *const ee_base::ustring::EeUWideStringObj;
                if line.is_null() {
                    return Some(0);
                }
                let bytes = { (*line).bytes() };
                i64::from(bytes == s.unwrap_or(&[]))
            }
            O::EditEnter => {
                let fields = ee_ui::direct::fields(ptr(p));
                // SAFETY: p is a live UIEditBox*
                let handled = !fields.is_null() && {
                    ee_ui::controlobj::ee_ui_control_kind_virt(
                        fields,
                        ptr(p),
                        ee_ui::controlobj::EeUiControlSlot::ProcessEnterKey,
                        0,
                    )
                };
                if !handled {
                    ee_ui::direct::edit_call(ptr(p), ee_ui::editobj::EeUiEditCall::ProcessEnterKey, 0, 0);
                }
                0
            }
            O::BitmapGeBitmap => ee_ui::direct::with_fields(ptr(p), |r| {
                // SAFETY: mKindRecord is a live EeUiBitmapFields* for a UIBitmap
                (*(r.mKindRecord as *const ee_ui::mediaobj::EeUiBitmapFields)).mBitmap as usize as i64
            })
            .unwrap_or(0),
            O::TerrainTypeCount | O::TerrainColorCount => {
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(0);
                };
                ee_ui::listobj::ee_ui_list_lines(&list, 0) as u32 as i64
            }
            O::TerrainTypeSelection | O::TerrainColorSelection => {
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(0);
                };
                // SAFETY: live list and writable out c_ulong*
                ee_ui::listobj::ee_ui_list_current_selection(&list, a[0] as *mut u32) as i64
            }
            O::TerrainTypeTexture | O::TerrainTypeColorSet => {
                #[repr(C)]
                struct TerrainLine {
                    _name: ee_base::ustring::EeUWideStringObj,
                    texture: usize,
                    color_set: i32,
                }
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(0);
                };
                let line_ptr = ee_ui::listobj::ee_ui_list_line(&list, 0, a[0] as u32 as usize) as *const TerrainLine;
                if line_ptr.is_null() {
                    return Some(0);
                }
                // SAFETY: live EESEUITerrainTypeLB line (EESEUITTData)
                let line = { &*line_ptr };
                if op == O::TerrainTypeTexture {
                    line.texture as i64
                } else {
                    line.color_set as i64
                }
            }
            O::TerrainTypePick | O::TerrainColorPick => {
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(0);
                };
                // SAFETY: live list; ChangeSelectionIndex(a[0], true, false) -> flags = 1
                {
                    ee_ui::listobj::ee_ui_list_virtual(
                        &list,
                        ee_ui::listobj::EeUiListSlot::ChangeSelectionIndex,
                        a[0] as u32 as isize,
                        1,
                        0,
                        null_mut(),
                    );
                }
                0
            }
            O::TerrainColorSetSize | O::TerrainColorSetFirst => {
                #[repr(C)]
                struct ColorVec {
                    first: *const [f32; 3],
                    last: *const [f32; 3],
                    _end: *const [f32; 3],
                }
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(0);
                };
                let v_ptr = ee_ui::listobj::ee_ui_list_line(&list, 0, a[0] as u32 as usize) as *const ColorVec;
                if v_ptr.is_null() {
                    return Some(0);
                }
                // SAFETY: live EESEUITerrainColorLB line (std::vector<GEColor>)
                let v = { &*v_ptr };
                if op == O::TerrainColorSetSize {
                    // SAFETY: first..last is a valid contiguous slice of GEColor
                    v.last.offset_from(v.first) as i64
                } else {
                    v.first as usize as i64
                }
            }
            O::BrushRect => {
                if p != 0 && a[0] != 0 {
                    // SAFETY: p is a live EEUIFSEBrushGroup*, a[0] is caller's [f32; 4] out buffer
                    let g = &*(cptr::<crate::screens::editor_seplx::EeScreensSeBrushGroup>(p));
                    *(core::ptr::with_exposed_provenance_mut::<[f32; 4]>(a[0] as usize)) =
                        [g.left, g.top, g.right, g.bottom];
                }
                0
            }
            O::BrushHighlight => {
                if p == 0 {
                    0
                } else {
                    // SAFETY: p is a live EEUIFSEBrushGroup*
                    i64::from((*(cptr::<crate::screens::editor_seplx::EeScreensSeBrushGroup>(p))).highlight_shown)
                }
            }
            O::BrushCentered => {
                if p == 0 {
                    0
                } else {
                    // SAFETY: p is a live EEUIFSEBrushGroup*
                    i64::from((*(cptr::<crate::screens::editor_seplx::EeScreensSeBrushGroup>(p))).centered)
                }
            }
            O::BrushSize => {
                if p == 0 {
                    0
                } else {
                    // SAFETY: p is a live EEUIFSEBrushGroup*
                    (*(cptr::<crate::screens::editor_seplx::EeScreensSeBrushGroup>(p))).brush_size as i64
                }
            }
            O::LoadThreadPostDone => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct LoadThread {
                    _editor: *mut c_void,
                    thread: *const ee_base::ts::EeTsThread,
                    _created: *mut c_void,
                    _done: *mut c_void,
                    _queue_done: *const ee_base::ts::EeTsEvent,
                }
                // SAFETY: p is a live EESELoadThread*
                {
                    let t = &*(cptr::<LoadThread>(p));
                    ee_base::ts::ee_ts_thread_post(
                        t.thread,
                        crate::screens::editor_ids::EE_SCREENS_SE_LOAD_THREAD_MESSAGE_QUEUE_DONE as u32,
                        null_mut(),
                        null_mut(),
                        true,
                    ) as i64
                }
            }
            O::LoadThreadWaitDone => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct LoadThread {
                    _editor: *mut c_void,
                    _thread: *const ee_base::ts::EeTsThread,
                    _created: *mut c_void,
                    _done: *mut c_void,
                    queue_done: *const ee_base::ts::EeTsEvent,
                }
                // SAFETY: p is a live EESELoadThread*
                {
                    let t = &*(cptr::<LoadThread>(p));
                    ee_base::ts::ee_ts_event_wait(t.queue_done, u32::MAX);
                }
                0
            }
            O::LoadThreadClearDone => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct LoadThread {
                    _editor: *mut c_void,
                    _thread: *const ee_base::ts::EeTsThread,
                    _created: *mut c_void,
                    _done: *mut c_void,
                    queue_done: *const ee_base::ts::EeTsEvent,
                }
                // SAFETY: p is a live EESELoadThread*
                {
                    let t = &*(cptr::<LoadThread>(p));
                    ee_base::ts::ee_ts_event_clear(t.queue_done);
                }
                0
            }
            O::UnitBuildWall => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct SeUnitParts {
                    _rhombus: *mut c_void,
                    build_wall: crate::screens::mouse_modes::EeScreensBuildWallFields,
                    _build_gate: crate::screens::mouse_modes::EeScreensBuildGateFields,
                }
                // SAFETY: p is a live EESEUnit*
                core::ptr::addr_of!((*(cptr::<SeUnitParts>(p))).build_wall) as usize as i64
            }
            O::UnitBuildGate => {
                if p == 0 {
                    return Some(0);
                }
                #[repr(C)]
                struct SeUnitParts {
                    _rhombus: *mut c_void,
                    _build_wall: crate::screens::mouse_modes::EeScreensBuildWallFields,
                    build_gate: crate::screens::mouse_modes::EeScreensBuildGateFields,
                }
                // SAFETY: p is a live EESEUnit*
                core::ptr::addr_of!((*(cptr::<SeUnitParts>(p))).build_gate) as usize as i64
            }
            #[cfg(not(test))]
            O::SeaNew => {
                // SAFETY: allocates EEARust(EE_SCREENS_GA_EDITOR_WHOLE), binds and begins EeScreensSewAction
                {
                    let act = crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_WHOLE,
                    );
                    let w = crate::screens::editor_whole_ffi::ee_screens_sew_new(
                        act,
                        a[0] as u32,
                        ptr(p),
                        a[1] as i32,
                        a[2] as i32,
                        a[3] as i32,
                        a[4] as i32,
                    );
                    (*crate::screens::actions::ga_fields(act as usize)).mAction = w.clone();
                    if let Some(ref w) = w {
                        crate::screens::editor_whole_ffi::ee_screens_sew_begin(w);
                    }
                    act as usize as i64
                }
            }
            #[cfg(not(test))]
            O::PaintNew => {
                // SAFETY: allocates EEARust(EE_SCREENS_GA_EDITOR_PAINT) and binds EeScreensSeaPaint
                {
                    let act = crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_PAINT,
                    );
                    let paint = crate::screens::editor_actions_ffi::ee_screens_sea_paint_new(
                        a[0] as u32,
                        a[1] as i32,
                        a[2] as i32,
                    );
                    (*crate::screens::actions::ga_fields(act as usize)).mPaint = Some(paint);
                    act as usize as i64
                }
            }
            #[cfg(not(test))]
            O::ClickNew => {
                // SAFETY: allocates EESEAMouseClick
                {
                    crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_CLICK,
                    ) as usize as i64
                }
            }
            #[cfg(not(test))]
            O::TsClickNew => {
                // SAFETY: allocates EESETSAMouseClick
                {
                    crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_TRIGGER_CLICK,
                    ) as usize as i64
                }
            }
            #[cfg(not(test))]
            O::LassoNew => {
                // SAFETY: allocates EESEALasso
                {
                    crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_LASSO,
                    ) as usize as i64
                }
            }
            #[cfg(not(test))]
            O::ClickExecute => {
                if p == 0 {
                    return Some(0);
                }
                // SAFETY: p is a live EEARust*
                {
                    crate::screens::game_actions_ffi::ee_screens_ga_click_execute(
                        crate::screens::actions::ga_fields(p).cast(),
                        f[0],
                        f[1],
                        false,
                        0,
                        a[0] != 0,
                        0.0,
                        false,
                    );
                }
                0
            }
            O::LassoSetSelect => {
                if p == 0 {
                    return Some(0);
                }
                let rect = ee_base::math::types::GeRectangle { bottom: f[3], left: f[0], right: f[2], top: f[1] };
                // SAFETY: p is a live EEARust*; rect is live
                {
                    (*crate::screens::actions::ga_fields(p)).mMessage = gc::msg_objs::ee_gamecpp_msg_select_units(
                        core::ptr::from_ref(&rect).cast::<c_void>(),
                        a[0] as i32,
                        a[1] as u8,
                    );
                }
                0
            }
            #[cfg(not(test))]
            O::QuickSaveNew => {
                #[repr(C)]
                struct ActionWithName {
                    _action: crate::screens::actions::RustAction,
                    _point: Ge2DPoint,
                    _edges: ee_base::math::types::GeRectangle,
                    _poll: ee_base::time::EeTimePoll,
                    _text: ee_base::ustring::EeUWideStringObj,
                    _player_name: ee_base::ustring::EeUWideStringObj,
                    _game_name: ee_base::ustring::EeUWideStringObj,
                    _file_name: ee_base::ustring::EeUStringObj,
                    _description: ee_base::ustring::EeUStringObj,
                    name: ee_base::ustring::EeUStringObj,
                }
                // SAFETY: allocates EESEAQuickSaveLoad and assigns mName
                {
                    let act = crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_QUICK,
                    );
                    (*(act as *mut ActionWithName)).name.assign_bytes(s.unwrap_or(&[]));
                    act as usize as i64
                }
            }
            O::TerrainColorType => {
                let t = ee_data::db_tables::terrains().at(a[0] as i32 as u32 as usize)
                    as *const ee_data::tables::EeDataTerrainFields;
                if t.is_null() {
                    0
                } else {
                    // SAFETY: valid terrain index
                    (*t).mColorType as i64
                }
            }
            O::MemNew => {
                use ee_base::fs::spec::{EeFsMemFileObj, TempSpec, EE_FS_KIND_MEMORY};
                use ee_base::ustring::EeUStringObj;
                let mut spec = TempSpec::startup().into_inner();
                spec.kind = EE_FS_KIND_MEMORY;
                let state = Box::into_raw(Box::new(ee_base::fs::EeFsMemFile::new(
                    a[0] as u32 as usize,
                    a[1] != 0,
                    a[2] as u32 as usize,
                )));
                let temporary_file_name = EeUStringObj::new();
                Box::into_raw(Box::new(EeFsMemFileObj { spec, temporary_file_name, state, owns_state: true })) as usize
                    as i64
            }
            O::MemFree => {
                if p != 0 {
                    // SAFETY: p came from O::MemNew
                    gc::persistent::MemFile::free(p);
                }
                0
            }
            O::MemLoad => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                let st = &mut *(*(cptr::<ee_base::fs::spec::EeFsMemFileObj>(p))).state;
                st.load_prefixed(&mut ee_base::fs::CppFile(ptr(a[0] as usize))) as i64
            }
            O::MemLength => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                ee_base::fs::CppFile(ptr(p)).length(&mut *(a[0] as *mut u32)) as i64
            }
            O::ChunkNew => Box::into_raw(Box::new(ee_base::fs::EeFsChunk::new())) as usize as i64,
            O::ChunkFree => {
                if p != 0 {
                    // SAFETY: p came from O::ChunkNew
                    let mut chunk = Box::from_raw(ptr::<ee_base::fs::EeFsChunk>(p));
                    chunk.free();
                }
                0
            }
            O::ChunkSavePersistent => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                use gc::global_objects::{kSaveGameMajorVersion, kSaveGameMinorVersion};
                // SAFETY: p is a live EeFsChunk*, a[0] is a live EEPersistent*
                {
                    ee_base::fs::cppobj::ee_fs_chunk_save_persistent(
                        ptr::<ee_base::fs::EeFsChunk>(p),
                        kSaveGameMajorVersion,
                        kSaveGameMinorVersion,
                        ptr(a[0] as usize),
                    ) as i64
                }
            }
            O::ChunkSaveToFile => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                (*ptr::<ee_base::fs::EeFsChunk>(p)).save_to_file(&mut ee_base::fs::CppFile(ptr(a[0] as usize))) as i64
            }
            O::ChunkLoadFromFile => {
                if p == 0 || a[0] == 0 {
                    return Some(0);
                }
                (*ptr::<ee_base::fs::EeFsChunk>(p)).load_from_file(&mut ee_base::fs::CppFile(ptr(a[0] as usize))) as i64
            }
            O::CivListTabbedTo => {
                ee_ui::ctlslots::slot_of(ptr(p), ee_ui::controlobj::EeUiControlSlot::TabbedTo, 0, 0, &[0.0; 4]);
                0
            }
            O::CivListCopyData => {
                ee_ui::ctlslots::slot_long(ptr(p), ee_ui::controlobj::EeUiControlSlot::CopyData) as i64
            }
            O::ControlTabable => i64::from(
                ee_ui::ctlslots::slot_of(ptr(p), ee_ui::controlobj::EeUiControlSlot::GetTabable, 0, 0, &[0.0; 4]) != 0,
            ),
            O::WideNew => Box::into_raw(Box::new(ee_base::ustring::EeUWideStringObj::new())) as usize as i64,
            _ => return None,
        }
    };
    Some(r)
}

/// Direct Rust answers for [`EeSimDriverSed`] text cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sed_text`.
pub fn sed_direct_text(op: EeSimDriverSed, p: usize, a: i64, s: Option<&str>) -> Option<Vec<u8>> {
    use EeSimDriverSed as O;

    Some(unsafe {
        match op {
            O::ListData => {
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(Vec::new());
                };
                // SAFETY: list is a live UILBString's EeUiList; line is a live UWideString* or null
                let line = ee_ui::listobj::ee_ui_list_line(&list, 0, a as u32 as usize)
                    as *const ee_base::ustring::EeUWideStringObj;
                if line.is_null() {
                    Vec::new()
                } else {
                    (*line).bytes().to_vec()
                }
            }
            O::TerrainTypeName => {
                #[repr(C)]
                struct TerrainLine {
                    name: ee_base::ustring::EeUWideStringObj,
                    _texture: usize,
                    _color_set: i32,
                }
                let Some(list) = ee_ui::direct::list(ptr(p)) else {
                    return Some(Vec::new());
                };
                let line_ptr = ee_ui::listobj::ee_ui_list_line(&list, 0, a as u32 as usize) as *const TerrainLine;
                if line_ptr.is_null() {
                    Vec::new()
                } else {
                    // SAFETY: list is a live EESEUITerrainTypeLB's EeUiList
                    (*line_ptr).name.bytes().to_vec()
                }
            }
            O::SaveTextName => {
                let bytes = s.unwrap_or("").as_bytes();
                let mut buf = bytes.to_vec();
                buf.push(0);
                // SAFETY: buf is NUL-terminated
                {
                    let res =
                        gc::persist_text::ee_gamecpp_save_text_name(buf.as_ptr().cast(), bytes.len() as u32, a != 0);
                    if res.is_null() {
                        Vec::new()
                    } else {
                        std::ffi::CStr::from_ptr(res).to_bytes().to_vec()
                    }
                }
            }
            O::EditorSaveName => {
                // SAFETY: gScenarioExtension is a live static UString
                {
                    let ext = (*(core::ptr::addr_of!(gc::global_objects::gScenarioExtension)
                        as *const ee_base::ustring::EeUStringObj))
                        .bytes();
                    let mut full = Vec::with_capacity(11 + ext.len() + 1);
                    full.extend_from_slice(b"EEQuickSave");
                    full.extend_from_slice(ext);
                    let len = full.len();
                    full.push(0);
                    let res = gc::persist_text::ee_gamecpp_save_text_name(full.as_ptr().cast(), len as u32, true);
                    if res.is_null() {
                        Vec::new()
                    } else {
                        std::ffi::CStr::from_ptr(res).to_bytes().to_vec()
                    }
                }
            }
            // SAFETY: p is a live EEPlayer*
            O::PlayerName => {
                if p == 0 {
                    Vec::new()
                } else {
                    (*ee_sim::units::player_objects::names_of(p as u64)).mName.bytes_vec()
                }
            }
            // SAFETY: p is a live EEPlayer*
            O::PlayerCivilizationFile => {
                if p == 0 {
                    Vec::new()
                } else {
                    (*ee_sim::units::player_objects::names_of(p as u64)).mCivilizationFile.bytes_vec()
                }
            }
            O::SmMediaSection => {
                if p == 0 {
                    return Some(Vec::new());
                }
                let media = ee_sim::scenario::entry::manager_media(ptr(p));
                // SAFETY: media is &SM->mMediaStrings
                (*media.cast::<ee_sim::scenario::elements::EESMMediaStrings>()).section(a as usize).bytes().to_vec()
            }
            // SAFETY: p is a live UWideString*
            O::WideText => {
                if p == 0 {
                    Vec::new()
                } else {
                    (*(cptr::<ee_base::ustring::EeUWideStringObj>(p))).bytes().to_vec()
                }
            }
            O::TextText => {
                if p == 0 {
                    return Some(Vec::new());
                }
                // SAFETY: p is a live GEText*
                {
                    let s = ee_render::ge::smallobj::ee_ge_text_string(ee_render::ge::cppobj::plain::<
                        ee_render::ge::smallobj::EeGeText,
                    >(p)) as *const ee_base::ustring::EeUWideStringObj;
                    if s.is_null() {
                        Vec::new()
                    } else {
                        (*s).bytes().to_vec()
                    }
                }
            }
            O::StartupPath => {
                // SAFETY: static startup volume and directory strings
                {
                    let vol = (*ee_base::ustring::ee_ustring_startup_path(false)).bytes();
                    let dir = (*ee_base::ustring::ee_ustring_startup_path(true)).bytes();
                    [vol, dir].concat()
                }
            }
            O::EditText => {
                let ptr = ee_ui::direct::edit_call(ptr(p), ee_ui::editobj::EeUiEditCall::Line, a as u32 as isize, 0)
                    .unwrap_or(0) as *const std::ffi::c_char;
                if ptr.is_null() {
                    Vec::new()
                } else {
                    // SAFETY: live C string returned by UIEditBox::GetText
                    { std::ffi::CStr::from_ptr(ptr) }.to_bytes().to_vec()
                }
            }
            O::LabelText => {
                let mut f = [0f32; 4];
                let ptr = ee_ui::direct::label_call_f(
                    ptr(p),
                    ee_ui::labelobj::EeUiLabelCall::Line,
                    a as u32 as isize,
                    0,
                    &mut f,
                )
                .unwrap_or(0) as *const ee_base::ustring::EeUWideStringObj;
                if ptr.is_null() {
                    Vec::new()
                } else {
                    // SAFETY: live UWideString* returned by UITextLabel::GetText
                    (*ptr).bytes().to_vec()
                }
            }
            O::UiFormTypeName => form_type_name(p).as_bytes().to_vec(),
            _ => return None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null;

    #[test]
    fn constants_match_cpp_headers() {
        assert_eq!(K_ACTION_GET_NEXT_PATROL_POINT, 8020);
        assert_eq!(K_MODIFIER_SHIFT, 1);
        assert_eq!(
            (INPUT_EVENT_MOUSE_MOVE, INPUT_EVENT_MOUSE_DOWN, INPUT_EVENT_MOUSE_UP, INPUT_EVENT_KEY_CHAR),
            (2, 3, 6, 10)
        );
    }

    #[test]
    fn shift_modifier_direct() {
        let mut call = EeFixtureCall {
            op: EeFixtureOp::FxShiftModifier,
            h: 0,
            h2: 0,
            i: [0; 6],
            f: [0.0; 6],
            s: null(),
            ids: null(),
            n: 0,
            sink: null_mut(),
        };
        assert_eq!(fixture_direct(&mut call), Some(1));
    }

    #[test]
    fn null_handles_return_defaults_without_panicking() {
        let mk = |op| EeFixtureCall {
            op,
            h: 0,
            h2: 0,
            i: [0; 6],
            f: [0.0; 6],
            s: null(),
            ids: null(),
            n: 0,
            sink: null_mut(),
        };
        for op in [
            EeFixtureOp::CanGetTo,
            EeFixtureOp::FxMessageType,
            EeFixtureOp::FxMessageLocal,
            EeFixtureOp::FxMouseX,
            EeFixtureOp::FxMouseY,
            EeFixtureOp::FxTileSeenByLocal,
            EeFixtureOp::FxCalamityCount,
            EeFixtureOp::FxCalamityEnumAt,
            EeFixtureOp::FxCalamityTimeAlive,
            EeFixtureOp::CanDelete,
            EeFixtureOp::Distance,
            EeFixtureOp::PatrolAction,
            EeFixtureOp::FxMapSize,
            EeFixtureOp::FxActiveGroup,
            EeFixtureOp::FxGroupUnitCount,
            EeFixtureOp::FxGroupUnit,
            EeFixtureOp::FxNearestTown,
            EeFixtureOp::FxGoalAttackTarget,
            EeFixtureOp::SelectControl,
            EeFixtureOp::CanGather,
            EeFixtureOp::SeenBy,
            EeFixtureOp::LastQueued,
            EeFixtureOp::FxScreenCount,
            EeFixtureOp::FxWindowAt,
            EeFixtureOp::FxWindowWidth,
            EeFixtureOp::FxWindowHeight,
            EeFixtureOp::FxSelectCaptured,
            EeFixtureOp::FxStatusButtonShows,
            EeFixtureOp::FxStatusButtonCenter,
            EeFixtureOp::FxGoalKind,
            EeFixtureOp::FxBuildQueueSize,
            EeFixtureOp::FxBuildQueueAt,
            EeFixtureOp::FxCompVisible,
            EeFixtureOp::FxLabelTextLen,
            EeFixtureOp::FxLabelTextAt,
            EeFixtureOp::FxButtonTextLen,
            EeFixtureOp::FxButtonTextAt,
            EeFixtureOp::FxGameNameLen,
            EeFixtureOp::FxGameNameAt,
        ] {
            let mut c = mk(op);
            assert_eq!(fixture_direct(&mut c), Some(0), "fixture_direct({op:?})");
        }
        assert_eq!(fixture_direct(&mut mk(EeFixtureOp::FxScreenEventOf)), Some(-1));

        let zeros = [0i64; 6];
        let fzeros = [0.0f32; 4];
        for op in [
            EeSimDriverSim::EditorForm,
            EeSimDriverSim::ScreenEventCode,
            EeSimDriverSim::MiniMapSnapshot,
            EeSimDriverSim::DmPhysLastOos,
            EeSimDriverSim::DmPhysInputs,
            EeSimDriverSim::DmTownHullCount,
            EeSimDriverSim::DmTownHullX,
            EeSimDriverSim::DmTownHullY,
            EeSimDriverSim::DmCxAffectingUnitId,
            EeSimDriverSim::DmCxAeCount,
            EeSimDriverSim::DmCxWpCount,
            EeSimDriverSim::DmCxQueues,
            EeSimDriverSim::DmCxQueueSize,
            EeSimDriverSim::DmCxGoal,
            EeSimDriverSim::DmMapRegions,
            EeSimDriverSim::DialogShowing,
            EeSimDriverSim::DmNodeUnitId,
        ] {
            assert_eq!(sim_direct(op, 0, &zeros, &fzeros), Some(0), "sim_direct({op:?})");
        }
        assert_eq!(sim_direct(EeSimDriverSim::DmCxCommand, 0, &zeros, &fzeros), Some(-1));
        assert_eq!(sim_direct(EeSimDriverSim::DmCalClass, 0, &zeros, &fzeros), Some(-1));
        assert_eq!(sim_direct_float(EeSimDriverSim::DmCxAeX, 0, &zeros), Some(0.0));
        assert_eq!(sim_direct_float(EeSimDriverSim::DmCxWpX, 0, &zeros), Some(0.0));

        for op in [
            EeSimDriverSed::ControlBgColor,
            EeSimDriverSed::EdgeScrollEdges,
            EeSimDriverSed::SpecGets,
            EeSimDriverSed::TextFgColor,
            EeSimDriverSed::FontHeight,
            EeSimDriverSed::GeBitmapTexture,
            EeSimDriverSed::GhostSetPosition,
            EeSimDriverSed::OptionsPlayerColor,
            EeSimDriverSed::PlayerResourceCap,
            EeSimDriverSed::PlayerEnemy,
            EeSimDriverSed::GhostUnitType,
            EeSimDriverSed::FormRust,
            EeSimDriverSed::SelectedUnitId,
            EeSimDriverSed::ListGeText,
            EeSimDriverSed::BrushSize,
            EeSimDriverSed::UnitBuildWall,
            EeSimDriverSed::MemLoad,
            EeSimDriverSed::ChunkSaveToFile,
        ] {
            assert_eq!(sed_direct(op, 0, &zeros, &fzeros, None), Some(0), "sed_direct({op:?})");
        }
        for op in [
            EeSimDriverSed::ListData,
            EeSimDriverSed::TerrainTypeName,
            EeSimDriverSed::PlayerName,
            EeSimDriverSed::PlayerCivilizationFile,
            EeSimDriverSed::SmMediaSection,
            EeSimDriverSed::WideText,
            EeSimDriverSed::TextText,
        ] {
            assert_eq!(sed_direct_text(op, 0, 0, None), Some(Vec::new()), "sed_direct_text({op:?})");
        }
    }
}
