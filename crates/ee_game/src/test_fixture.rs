//! Direct Rust host implementations for the in-process UI fixture and EE-SIM drivers (TEST ONLY).
//!
//! Answers operations that read Rust-owned records or call Rust FFI directly, reducing the C++ host
//! switches in `src/Empire Earth/Empire Earth/EETestFixture.cpp` to only the minimal C++ glue that
//! still touches C++-only objects or layouts.

use std::ffi::c_void;
use std::ptr::null_mut;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint};

use crate::fixture::host::{EeFixtureCall, EeFixtureOp};
use crate::gamecpp as gc;
use crate::sim_driver::sed_host::EeSimDriverSed;
use crate::sim_driver::sim_ops::EeSimDriverSim;

/// `kActionGetNextPatrolPoint` (unit_ids.h).
const K_ACTION_GET_NEXT_PATROL_POINT: i32 = 8020;
/// `kModifierShift` (lle_enums.h).
const K_MODIFIER_SHIFT: i64 = 1;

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
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// Direct Rust answers for [`EeFixtureOp`] cases that previously bounced through `EETestFixture.cpp`'s
/// `EEFixtureHost`. Returns `None` for operations still handled by C++.
pub fn fixture_direct(c: &mut EeFixtureCall) -> Option<i64> {
    use ee_sim::units::cu_world::{EE_UNITS_CU_DO_CAN_DELETE, EE_UNITS_CU_DO_FIND_NEAREST_TOWN};
    use ee_sim::units::goal_obj;
    use ee_sim::units::rust_goal::{EE_UNITS_GOAL_PATROL_GROUP, EE_UNITS_GOAL_PATROL_TARGET};
    use ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_DISTANCE_3D;
    use gc::records as rec;
    use EeFixtureOp as Op;

    let i = c.i;
    let r = match c.op {
        Op::CanGetTo => {
            if c.h == 0 {
                return Some(0);
            }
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
            i64::from(crate::lle::nemsg::message_type(c.h as usize))
        }
        Op::FxMessageLocal => {
            if c.h == 0 {
                return Some(0);
            }
            let cur = rec::world_current_player(rec::g_world());
            if cur != 0 {
                let slot = crate::lle::nemsg::originating_slot(c.h as usize);
                let by_slot = gc::world::ee_gamecpp_world_player_by_slot(ptr(rec::g_world()), slot) as usize;
                i64::from(by_slot == cur)
            } else {
                0
            }
        }
        Op::FxMouseLock => {
            #[cfg(not(test))]
            if !gc::globals::get!(gMouse).is_null() {
                crate::rts::ge_direct::mouse_input_enter();
            }
            0
        }
        Op::FxMouseUnlock => {
            #[cfg(not(test))]
            if !gc::globals::get!(gMouse).is_null() {
                crate::rts::ge_direct::mouse_input_leave();
            }
            0
        }
        Op::FxMouseX => {
            c.f[0] = ee_render::gfx::input_views::mouse_position().unwrap_or_default().x;
            0
        }
        Op::FxMouseY => {
            c.f[0] = ee_render::gfx::input_views::mouse_position().unwrap_or_default().y;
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
            gc::calamity_objects::calamity_class_fields(kl as u64).map_or(0, |class| class.mClassEnum as u32 as i64)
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
            rec::cal_mut(cal).mTimeAlive as i32 as i64
        }
        Op::CanDelete => {
            if c.h == 0 {
                return Some(0);
            }
            i64::from({ sys::ee_units_cu_body(EE_UNITS_CU_DO_CAN_DELETE, ptr(c.h as usize), 0, 0, 0) } != 0)
        }
        Op::Distance => {
            if c.h == 0 {
                c.f[0] = 0.0;
                return Some(0);
            }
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
                ee_sim::units::player_lists::active_group(cur as u64).raw() as i64
            } else {
                0
            }
        }
        Op::FxGroupUnitCount => {
            if c.h == 0 {
                0
            } else {
                sys::ee_units_group_len(ptr::<_>(c.h as usize)) as i64
            }
        }
        Op::FxGroupUnit => {
            if c.h == 0 {
                0
            } else {
                sys::ee_units_group_unit(ptr::<_>(c.h as usize), i[0] as i32) as usize as i64
            }
        }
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
            ee_sim::combat::goal_attack::ee_combat_attack_of(c.h).target as i64
        }
        Op::Chat => {
            gc::wstr::add_chat_text(b"TEST chat line: the chat display (EEUICChatLine)");
            1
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
            i64::from(sys::ee_units_cgq_is_seen_by(c.h, c.h2, true))
        }
        Op::LastQueued => {
            if c.h == 0 {
                return Some(0);
            }
            rec::try_with_unit(c.h as usize, |u| {
                u.owned_goal_queue(0).and_then(|q| q.goals.last()).copied().unwrap_or(0) as i64
            })
            .unwrap_or(0)
        }
        Op::Window => {
            if gc::globals::get!(gRasterizer).is_null() {
                return Some(0);
            }
            // There is no screen during rasterizer reactivation after settings changes.
            let screen = gc::rast::screen_index();
            if screen >= gc::rast::rast().screen_count() {
                return Some(0);
            }
            let window = gc::rast::rast_on(screen).window_handle();
            let Some((width, height)) = ee_render::ge::smallobj::window_client_size(window) else { return Some(0) };
            c.i[0] = i64::from(width);
            c.i[1] = i64::from(height);
            1
        }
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
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_CENTER_CAMERA)
                as i64
        }
        #[cfg(test)]
        Op::FxNewCenterCamera => 0,
        #[cfg(not(test))]
        Op::FxCenterCameraAt => {
            if c.h == 0 {
                return Some(0);
            }
            gc::game_actions_cpp_host::with_fields(c.h as usize, |r| {
                crate::screens::game_actions_ffi::ee_screens_ga_set_location(r, i[0] as i32, i[1] as i32);
            });
            0
        }
        #[cfg(test)]
        Op::FxCenterCameraAt => 0,
        Op::FxPickUnit => gc::picker::pick_default_at([c.f[0], c.f[1]], i[0] as i32, false) as i64,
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
        Op::FxGoalGatherResource | Op::FxGoalPatrolTarget | Op::FxGoalPatrolGroup if c.h == 0 => 0,
        Op::FxGoalGatherResource => goal_obj::gather_units(c.h).0 as i64,
        Op::FxGoalPatrolTarget => goal_obj::invoke(c.h, EE_UNITS_GOAL_PATROL_TARGET, (0, 0)),
        Op::FxGoalPatrolGroup => goal_obj::invoke(c.h, EE_UNITS_GOAL_PATROL_GROUP, (0, 0)),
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
        Op::FxCalamityClassEnum | Op::FxCalamityClassTarget => {
            let Some(class) = gc::calamity_objects::calamity_class_fields(c.h) else { return Some(0) };
            if matches!(c.op, Op::FxCalamityClassEnum) {
                class.mClassEnum as u32 as i64
            } else {
                ee_sim::tech::calamity_class::ee_calamity_class_target_kind(class.mClassEnum) as i32 as i64
            }
        }
        Op::FxLobbyOpen => i64::from(crate::won_glue::ee_app_won_lobby_state(0)),
        _ => return None,
    };
    Some(r)
}

/// Direct Rust answers for [`EeSimDriverSim`] cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sim`.
pub fn sim_direct(op: EeSimDriverSim, p: usize, a: &[i64; 6], _f: &[f32; 4]) -> Option<i64> {
    use gc::records as rec;
    use EeSimDriverSim as O;

    let r = match op {
        O::MiniMapSnapshot => {
            if ee_sim::app::capture::ee_app_capture_active() {
                crate::rts::minimap::with_map(|map| {
                    crate::app::world_capture::ee_app_capture_minimap_snapshot(&map.layers);
                });
            }
            0
        }
        O::DmPhysLastOos => {
            let phys = gc::globals::get!(gPhysics) as *const crate::physics::EePhysicsObject;
            if phys.is_null() {
                0
            } else {
                rec::physics_obj(phys as usize).members.mLastOutOfSynchChecksum as i64
            }
        }
        O::DmPhysSetLastOos => {
            let phys = gc::globals::get!(gPhysics) as *mut crate::physics::EePhysicsObject;
            if !phys.is_null() {
                rec::physics_obj(phys as usize).members.mLastOutOfSynchChecksum = a[0] as u32;
            }
            0
        }
        O::DmPhysInputs => {
            let phys = gc::globals::get!(gPhysics) as *const crate::physics::EePhysicsObject;
            if phys.is_null() {
                0
            } else {
                rec::physics_obj(phys as usize).members.mInputMessagesProcessed as i64
            }
        }
        O::DmCxCommand => {
            if p == 0 {
                return Some(-1);
            }
            let cmd = ee_sim::ids::ActionHandle::opt_raw(rec::cx(p).mCommand);
            ee_sim::units::script::action_kind(cmd as u64).map_or(-1, |kind| i64::from(kind as i32))
        }
        O::DmCxAffectingUnitId => {
            let Some(effect) = unit_effect(p, a[0], true) else { return Some(0) };
            let unit = ee_sim::ids::AreaOwnerHandle::opt_raw(crate::screens::area_effect_obj::fields(effect).mUnit);
            rec::try_with_unit(unit, |u| i64::from(u.rts.mUnitID)).unwrap_or(0)
        }
        O::PlayerSetStance => {
            if p == 0 || a[0] == 0 {
                return Some(0);
            }
            let has_map = !rec::g_rts().mMap.is_null();
            let refs = ee_sim::units::player::ee_units_player_refs(cptr(p));
            {
                ee_sim::units::player_diplomacy::ee_units_player_diplomacy(&refs, 0, ptr(a[0] as usize), 0, has_map);
            }
            0
        }
        O::ClassStep => {
            if p == 0 || a[0] == 0 {
                return Some(0);
            }
            let model = rec::uc_links(p).mPhysicsModel.raw();
            if let Some(kind) = ee_sim::units::pm::model_kind_of_raw(model) {
                sys::ee_units_pm_step0(kind, ptr(a[0] as usize));
            }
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
                rec::cx(p).mAreaEffects.len() as i64
            }
        }
        O::DmCxAffectingCount => {
            if p == 0 {
                0
            } else {
                rec::cx(p).mAffectingAreaEffects.len() as i64
            }
        }
        O::DmCalClass => {
            if p == 0 {
                return Some(-1);
            }
            let cl = rec::cal_links(p).mClass as usize;
            gc::calamity_objects::calamity_class_fields(cl as u64).map_or(-1, |class| class.mClassEnum as i64)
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
        O::DialogShowing => {
            let sm = rec::g_fields().mScenarioManager as usize;
            i64::from(
                gc::globals::get!(gScenarioSimDialogs)
                    && ee_sim::ids::ScenarioManagerId::from_raw(sm as u64)
                        .and_then(|mid| ee_sim::scenario::store::with_manager(mid, |mgr| mgr.fields.mIsShowingDialog))
                        .unwrap_or(false),
            )
        }
        O::DmCxWpCount => {
            if p == 0 {
                return Some(0);
            }
            rec::try_with_unit(p, |u| u.waypoints.as_deref().map_or(0, |wp| wp.len() as i64)).unwrap_or(0)
        }
        O::DmCxFrame => {
            if p == 0 {
                return Some(0);
            }
            rec::try_with_unit(p, |u| u.physical_model.frame as i64).unwrap_or(0)
        }
        O::DmCxQueues | O::DmCxQueueSize | O::DmCxGoal => {
            if p == 0 {
                return Some(0);
            }
            rec::try_with_unit(p, |u| goal_probe(u, op, a[0], a[1])).unwrap_or(0)
        }
        _ => return None,
    };
    Some(r)
}

/// A dump reads owned queues in place. No pointer into a unit outlives its arena borrow.
fn goal_probe(u: &ee_sim::world::unit::Unit, op: EeSimDriverSim, queue: i64, goal: i64) -> i64 {
    use EeSimDriverSim as O;
    if op == O::DmCxQueues {
        return u.goal_queues().len() as i64;
    }
    let Some(q) = usize::try_from(queue).ok().and_then(|index| u.owned_goal_queue(index)) else { return 0 };
    match op {
        O::DmCxQueueSize => q.len() as i64,
        O::DmCxGoal => usize::try_from(goal).ok().and_then(|index| q.goal(index)).unwrap_or(0) as i64,
        _ => 0,
    }
}

/// Copy just the effect identity under the unit borrow. The effect store and
/// the owner unit are accessed separately, never with the world still held.
fn unit_effect(unit: usize, index: i64, affecting: bool) -> Option<usize> {
    let index = usize::try_from(index).ok()?;
    if unit == 0 {
        return None;
    }
    gc::records::try_with_unit(unit, |u| {
        let effects = if affecting { &u.complex.mAffectingAreaEffects } else { &u.complex.mAreaEffects };
        effects.items().get(index).map(|item| item.raw())
    })
    .flatten()
    .filter(|&item| item != 0)
}

/// Floating-point simulation probes. Missing units and rows read as zero.
pub fn sim_direct_float(op: EeSimDriverSim, p: usize, a: &[i64; 6]) -> Option<f64> {
    use EeSimDriverSim as O;
    Some(match op {
        O::DmCxAeX | O::DmCxAeY => {
            let Some(effect) = unit_effect(p, a[0], false) else { return Some(0.0) };
            let point = crate::screens::area_effect_obj::fields(effect).mLocation;
            f64::from(if op == O::DmCxAeX { point.x } else { point.y })
        }
        O::DmCxWpX | O::DmCxWpY | O::DmCxWpZ | O::DmCxWpDistance | O::DmCxWpStart => {
            if p == 0 || a[0] < 0 {
                return Some(0.0);
            }
            gc::records::try_with_unit(p, |u| {
                let wp = u.waypoints.as_deref()?.get(a[0] as usize)?;
                Some(f64::from(match op {
                    O::DmCxWpX => wp.location[0],
                    O::DmCxWpY => wp.location[1],
                    O::DmCxWpZ => wp.location[2],
                    O::DmCxWpDistance => wp.distance,
                    _ => wp.start_distance,
                }))
            })
            .flatten()
            .unwrap_or(0.0)
        }
        _ => return None,
    })
}

/// Direct Rust answers for [`EeSimDriverSed`] cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sed`.
pub fn sed_direct(op: EeSimDriverSed, p: usize, a: &[i64; 6], f: &[f32; 4], s: Option<&[u8]>) -> Option<i64> {
    use ee_sim::units::ghost_more::EE_UNITS_GHOST_M_DO_SET_FARM_SLOT_TILE;
    use gc::records as rec;
    use EeSimDriverSed as O;

    let r = match op {
        O::TriggerStoring => i64::from(gc::globals::get!(gB4C3220)),
        O::ClickSetMessage => {
            gc::game_actions_cpp_host::with_fields(p, |r| r.mMessage = core::num::NonZeroUsize::new(a[0] as usize));
            0
        }
        #[cfg(not(test))]
        O::LassoSelectInRectangle => {
            if p == 0 {
                return Some(0);
            }
            let r = ee_base::math::types::GeRectangle { bottom: f[3], left: f[0], right: f[2], top: f[1] };
            gc::game_actions_cpp_host::with_fields(p, |action| {
                crate::screens::game_actions_ffi::ee_screens_ga_select_in_rectangle(action, &r);
            });
            0
        }
        O::SpecFOpen => {
            if p == 0 {
                return Some(0);
            }
            let mode = std::ffi::CString::new(s.unwrap_or(&[])).unwrap_or_default();
            ee_base::fs::CppFile(ptr(p)).as_file_mut().fopen(&mode) as i64
        }
        #[cfg(not(test))]
        O::PostAction => {
            crate::screens::actions_ffi::ee_screens_actions_post(p);
            0
        }
        #[cfg(test)]
        O::PostAction => 0,
        O::GhostSetPosition => {
            if p == 0 {
                return Some(0);
            }
            // p is the ghost's id (`to_raw`)
            ee_sim::units::obj_fields::with_ghost_mut(p as u64, |g| {
                g.transformation.m[0][3] = f[0];
                g.transformation.m[1][3] = f[1];
                g.transformation.m[2][3] = f[2];
            });
            0
        }
        O::SpecNew => ee_base::fs::path_obj::spec_object_new() as usize as i64,
        O::SpecSetDirectoryStartup => {
            if p == 0 {
                return Some(0);
            }
            let sub = s.unwrap_or(&[]);
            let mut file = ee_base::fs::CppFile(ptr(p));
            if let ee_base::fs::spec::FsFileMut::Spec(spec) = file.as_file_mut() {
                spec.directory.assign(ee_base::ustring::startup_path(true));
                spec.directory.append_bytes(sub);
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
        O::MouseSetPosition => {
            if !gc::globals::get!(gMouse).is_null() {
                ee_render::gfx::input_views::restore_mouse_position(Ge2DPoint { x: f[0], y: f[1] });
            }
            0
        }
        O::MapGetTile => gc::map::map_tile(gc::map::world_map(), a[0] as i32 as i64, a[1] as i32 as i64) as i64,
        O::OptionsPlayerColor | O::OptionsPlayerB36 => {
            // The digest uses zero-based slots, while player_mut expects a one-based player ID.
            let Some(id) = i32::try_from(a[0]).ok().and_then(|i| i.checked_add(1)) else { return Some(0) };
            gc::global_objects::with_world_options(|options| {
                options.player_mut(id).map_or(0, |slot| {
                    if op == O::OptionsPlayerColor {
                        slot.mColor as i64
                    } else {
                        i64::from(slot.mB36)
                    }
                })
            })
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
            sys::ee_units_ghost_create(a[0] as i32 as i64, pl, f[2], 0);
            0
        }
        O::GhostLocationToTile => {
            if p == 0 {
                return Some(0);
            }
            // p is the ghost's id (`to_raw`): its tile worked out from a copy, then stored
            let Some(g) = rec::ghost(p as u64) else { return Some(0) };
            let (mut x, mut y) = (g.fields.mTileX, g.fields.mTileY);
            ee_sim::units::uck_dispatch::game::location_to_tile(
                g.fields.class_handle(),
                [f[0], f[1], f[2]],
                &mut x,
                &mut y,
            );
            ee_sim::units::obj_fields::with_ghost_mut(p as u64, |g| (g.fields.mTileX, g.fields.mTileY) = (x, y));
            0
        }
        O::PlayerResourceCap => {
            if p == 0 || a[0] < 0 || (a[0] as usize) >= 7 {
                0
            } else {
                rec::saved(p).mResourceCaps[a[0] as usize] as i64
            }
        }
        O::PlayerEnemy => {
            if p == 0 || a[0] < 0 || (a[0] as usize) >= 17 {
                0
            } else {
                rec::saved(p).mEnemies[a[0] as usize] as i32 as i64
            }
        }
        O::GhostUnitType => {
            if p == 0 {
                return Some(0);
            }
            let uc = rec::ghost(p as u64).map_or(0, |g| g.fields.class_handle()) as usize;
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
            let uc = rec::ghost(p as u64).map_or(0, |g| g.fields.class_handle()) as usize;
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
            {
                sys::ee_units_ghost_more(
                    EE_UNITS_GHOST_M_DO_SET_FARM_SLOT_TILE,
                    p as u64,
                    null_mut(),
                    i64::from(a[0] as i32),
                    0,
                );
            }
            0
        }
        #[cfg(not(test))]
        O::SeaNew => {
            gc::editor_actions_host::sea_new(a[0] as u32, p, [a[1] as i32, a[2] as i32, a[3] as i32, a[4] as i32])
                as i64
        }
        #[cfg(not(test))]
        O::ClickNew => {
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_EDITOR_CLICK)
                as i64
        }
        #[cfg(not(test))]
        O::TsClickNew => {
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_TRIGGER_CLICK)
                as i64
        }
        #[cfg(not(test))]
        O::LassoNew => {
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_EDITOR_LASSO)
                as i64
        }
        #[cfg(not(test))]
        O::ClickExecute => {
            if p == 0 {
                return Some(0);
            }
            gc::game_actions_cpp_host::with_fields(p, |action| {
                crate::screens::game_actions_ffi::ee_screens_ga_click_execute(
                    action,
                    f[0],
                    f[1],
                    false,
                    0,
                    a[0] != 0,
                    0.0,
                    false,
                );
            });
            0
        }
        O::LassoSetSelect => {
            if p == 0 {
                return Some(0);
            }
            let rect = ee_base::math::types::GeRectangle { bottom: f[3], left: f[0], right: f[2], top: f[1] };
            gc::game_actions_cpp_host::with_fields(p, |action| {
                let msg = gc::msg_objs::ee_gamecpp_msg_select_units(rect, a[0] as i32, a[1] as u8);
                action.mMessage = core::num::NonZeroUsize::new(msg);
            });
            0
        }
        #[cfg(not(test))]
        O::QuickSaveNew => {
            crate::screens::editor_more_direct::named_editor_quick_action(false, s.unwrap_or_default()) as i64
        }
        O::TerrainColorType => {
            gc::db_media::editor_terrain(a[0] as i32).map_or(0, |terrain| i64::from(terrain.color_type))
        }
        _ => return None,
    };
    Some(r)
}

/// Direct Rust answers for [`EeSimDriverSed`] text cases moved out of `EETestFixture.cpp`'s `ee_simcpp_sed_text`.
pub fn sed_direct_text(op: EeSimDriverSed, p: usize, a: i64, s: Option<&str>) -> Option<Vec<u8>> {
    use EeSimDriverSed as O;

    Some(match op {
        O::SaveTextName => {
            let text = s.unwrap_or("").as_bytes();
            let bytes = text.split(|&b| b == 0).next().unwrap_or_default();
            gc::persist_text::save_text_name(bytes, text.len() as u32, a != 0)
        }
        O::EditorSaveName => gc::persist_text::quick_save_name(crate::sim_driver::sim_host::extension(1).as_bytes()),
        O::PlayerName => ee_sim::units::player_objects::player_name(p as u64),
        O::PlayerCivilizationFile => ee_sim::units::player_objects::player_civ_file(p as u64),
        O::SmMediaSection => ee_sim::ids::ScenarioManagerId::from_raw(p as u64)
            .and_then(|mid| {
                ee_sim::scenario::store::with_manager_mut(mid, |mgr| mgr.media_strings.section(a as usize).bytes_vec())
            })
            .unwrap_or_default(),
        O::StartupPath => {
            let vol = ee_base::ustring::startup_path(false).bytes();
            let dir = ee_base::ustring::startup_path(true).bytes();
            [vol, dir].concat()
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_save_names_keep_the_scenario_extension_and_c_string_boundary() {
        use EeSimDriverSed::{EditorSaveName, SaveTextName};
        assert_eq!(sed_direct_text(EditorSaveName, 0, 0, None).unwrap(), b"EEQuickSave.scn");
        let name = |keep, text| sed_direct_text(SaveTextName, 0, keep, Some(text)).unwrap();
        assert_eq!(name(0, "a.scn"), b"a.txt");
        assert_eq!(name(0, "ab\0long"), b"abtxt");
        assert_eq!(name(1, "ab\0long"), b"ab");
    }

    #[test]
    fn goal_probes_read_only_the_owned_queue_and_valid_index() {
        use EeSimDriverSim::{DmCxGoal, DmCxQueueSize, DmCxQueues};
        let mut u = ee_sim::world::unit::Unit::new(true);
        u.push_owned_goal_queue(Box::new(ee_sim::units::goals::EeUnitsGoalQueue {
            goals: vec![22, 0, 44],
            ..Default::default()
        }));
        assert_eq!(goal_probe(&u, DmCxQueues, 0, 0), 1);
        assert_eq!(goal_probe(&u, DmCxQueueSize, 0, 0), 3);
        assert_eq!(goal_probe(&u, DmCxGoal, 0, 2), 44);
        for (queue, goal) in [(0, 1), (1, 0), (-1, 0), (0, -1), (0, 3)] {
            assert_eq!(goal_probe(&u, DmCxGoal, queue, goal), 0);
        }
        u.drain_owned_goal_queues();
        assert_eq!(goal_probe(&u, DmCxQueueSize, 0, 0), 0);
    }

    #[test]
    fn constants_match_cpp_headers() {
        assert_eq!(K_ACTION_GET_NEXT_PATROL_POINT, 8020);
        assert_eq!(K_MODIFIER_SHIFT, 1);
    }

    #[test]
    fn shift_modifier_direct() {
        let mut call = EeFixtureCall { op: EeFixtureOp::FxShiftModifier, h: 0, h2: 0, i: [0; 6], f: [0.0; 6] };
        assert_eq!(fixture_direct(&mut call), Some(1));
    }

    #[test]
    fn scripted_placements_share_the_live_tools_and_reject_retired_tabs() {
        use crate::screens::mouse_modes::{EeScreensSeUnitParts as Parts, UnitPartsOwner};
        use std::sync::Arc;
        assert!(Parts::lookup(0).is_none());
        let mut active = Arc::new(UnitPartsOwner::take(Parts::register()));
        let retained = Arc::clone(&active);
        let id = active.id();
        let tools = Parts::lookup(id).unwrap();
        assert_eq!(tools.wall.editor_tab(), Some(id));
        assert_eq!(tools.gate.editor_tab(), Some(id));
        tools.wall.set(|w| w.start.x = 17.5);
        tools.gate.set(|g| g.direction = 3);
        let call = Parts::lookup(id).unwrap();
        active = Arc::new(UnitPartsOwner::take(Parts::register()));
        assert!(Parts::lookup(id).is_some());
        drop(retained);
        assert!(Parts::lookup(id).is_none());
        assert_eq!(call.wall.snapshot().start.x, 17.5);
        assert_eq!(call.gate.snapshot().direction, 3);
        let next = active.id();
        assert_ne!(next, id);
        assert_eq!(Parts::lookup(next).unwrap().wall.snapshot().start.x, -99.0);
        drop(active);
        assert!(Parts::lookup(next).is_none());
    }

    #[test]
    fn null_handles_return_defaults_without_panicking() {
        let mk = |op| EeFixtureCall { op, h: 0, h2: 0, i: [0; 6], f: [0.0; 6] };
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
            EeFixtureOp::CanGather,
            EeFixtureOp::SeenBy,
            EeFixtureOp::LastQueued,
            EeFixtureOp::Window,
            EeFixtureOp::FxGoalKind,
            EeFixtureOp::FxBuildQueueSize,
            EeFixtureOp::FxBuildQueueAt,
        ] {
            let mut c = mk(op);
            assert_eq!(fixture_direct(&mut c), Some(0), "fixture_direct({op:?})");
        }

        let zeros = [0i64; 6];
        let fzeros = [0.0f32; 4];
        for op in [
            EeSimDriverSim::MiniMapSnapshot,
            EeSimDriverSim::DmPhysLastOos,
            EeSimDriverSim::DmPhysInputs,
            EeSimDriverSim::DmCxAffectingUnitId,
            EeSimDriverSim::DmCxAeCount,
            EeSimDriverSim::DmCxWpCount,
            EeSimDriverSim::DmCxQueues,
            EeSimDriverSim::DmCxQueueSize,
            EeSimDriverSim::DmCxGoal,
            EeSimDriverSim::DialogShowing,
        ] {
            assert_eq!(sim_direct(op, 0, &zeros, &fzeros), Some(0), "sim_direct({op:?})");
        }
        assert_eq!(sim_direct(EeSimDriverSim::DmCxCommand, 0, &zeros, &fzeros), Some(-1));
        assert_eq!(sim_direct(EeSimDriverSim::DmCalClass, 0, &zeros, &fzeros), Some(-1));
        assert_eq!(sim_direct_float(EeSimDriverSim::DmCxAeX, 0, &zeros), Some(0.0));
        assert_eq!(sim_direct_float(EeSimDriverSim::DmCxWpX, 0, &zeros), Some(0.0));

        for op in [
            EeSimDriverSed::GhostSetPosition,
            EeSimDriverSed::OptionsPlayerColor,
            EeSimDriverSed::PlayerResourceCap,
            EeSimDriverSed::PlayerEnemy,
            EeSimDriverSed::GhostUnitType,
        ] {
            assert_eq!(sed_direct(op, 0, &zeros, &fzeros, None), Some(0), "sed_direct({op:?})");
        }
        for op in [EeSimDriverSed::PlayerName, EeSimDriverSed::PlayerCivilizationFile, EeSimDriverSed::SmMediaSection] {
            assert_eq!(sed_direct_text(op, 0, 0, None), Some(Vec::new()), "sed_direct_text({op:?})");
        }
    }
}
