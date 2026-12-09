//! EEUGRust.cpp's hosts' statements that were one call of a unit, class or continent manager member whose inline
//! body is one call of a Rust entry point (the units' lane, round 17, fork B): the goals' host (`GoalOp`, asked
//! through [`goal_view`](super::goal_view::goal_view)) and the tree gathering's (`ee_units_gt_host`) answered here
//! with the entry point the member called, before the C++ host is asked; their cases left the switches. As the
//! members: a `long` truncated, a bool 0 or 1; the class kind casts (`EEUnitClassOfKind`) are the class itself.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::tech::calamity_class::EeCalamityClassFields;
use crate::units::{cu_fwd_view, goal_split, kinds, rec, rust_goal};
use crate::world::game_hooks;

use crate::units::goal_split::{
    EE_UNITS_GOAL_HOST_X_AIRPLANE_UNLOAD_TILES, EE_UNITS_GOAL_HOST_X_FIND_ACTION, EE_UNITS_GOAL_HOST_X_PATH_AREA_AT,
    EE_UNITS_GOAL_HOST_X_TRANSPORT_UNLOAD_TILES,
};
use crate::units::rust_goal::{
    EeUnitsGoalIo, EE_UNITS_GOAL_HOST_FACES_POINT, EE_UNITS_GOAL_HOST_FACES_TARGET, EE_UNITS_GOAL_HOST_FIND_STORAGE,
};
use crate::units::uai_fwd_view::class_of;

/// `class->FindAction(key)`
pub(crate) fn find_action(class: u64, key: i64) -> u64 {
    let script = crate::units::host_fwd::with_class(class, |c| c.links.mAIScript.raw() as u64).unwrap_or(0);
    crate::units::script::ee_units_script_find(script, key as i32 as i32)
}

fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

fn read_unit<R>(unit: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    crate::units::rec::with_unit(unit, f)
}

/// `unit->mWaypoints.size()`
fn waypoint_count(unit: u64) -> usize {
    read_unit(unit, |u| u.waypoints.as_deref().map_or(0, |w| w.len())).unwrap_or(0)
}

/// The answer of the goals' host's statement `op` when its member's body is Rust (None: the C++ host's).
///
/// # Safety
/// As the host's: `a` the goal's live complex unit, `b` its target, `io` the operation's values (`text` the four
/// tiles of the unload tiles' statements).
pub(crate) unsafe fn goal_fwd(op: i32, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> Option<i64> {
    {
        use crate::world::unit_arrays::{mut_at, ref_at};
        Some(match op {
            // units round 20 (fork C): the unit's Dereference (its count, cu_fwd_view.rs) and the owner's patrol group
            // (player_body.rs)
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_REFERENCE => {
                crate::units::cu_fwd_view::unit_reference(a);
                0
            }
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_CALAMITY_PLACE => {
                (crate::host::game().ee_gamecpp_calamity_class_place)(p(a), p(b), io.i[0] as u32, io.i[1] as u32);
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_CREATE_UNIT_CALAMITY => i64::from((crate::host::game()
                .ee_units_g_calamity_create)(
                2,
                io.i[0] as u32,
                io.i[1] as u32,
                io.i[2] as u32,
                0,
                0,
                io.i[3] as u32,
            )),
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_CREATE_LOCATION_CALAMITY => i64::from((crate::host::game()
                .ee_units_g_calamity_create)(
                1,
                io.i[0] as u32,
                io.i[1] as u32,
                0,
                io.i[2] as i32,
                io.i[3] as i32,
                io.i[4] as u32,
            )),
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_CREATE_GLOBAL_CALAMITY => i64::from((crate::host::game()
                .ee_units_g_calamity_create)(
                0,
                io.i[0] as u32,
                io.i[1] as u32,
                0,
                0,
                0,
                io.i[3] as u32,
            )),
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_RESET_SAVED_GROUP => {
                crate::units::player_stats::player_record(rec::unit_player_handle(a), 1, 6, 1);
                0
            }
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_CAN_CAST_AT => i64::from(
                (crate::host::game().ee_gamecpp_calamity_class_can_cast)(
                    [a, b, 0],
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at::<[f32; 3]>(io.i[7] as usize) },
                    [io.i[0] as u32, io.i[1] as u32],
                    true,
                ) == 0,
            ),
            crate::units::goal_more::EE_UNITS_GOAL_HOST_X_MINING_BEAM_EFFECT => {
                crate::units::host_fwd::create_unit_to_point_effect(
                    a,
                    [io.f[0], io.f[1], io.f[2]],
                    crate::units::host_fwd::graphic_effect(
                        crate::game_ids::EEGraphicEffectID::kGraphicEffectSpaceCitizenMiningBeam as u32,
                    ),
                    io.i[7] as u64,
                    0,
                );
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_SPACE_WALL => {
                crate::units::uu_body::game::ee_units_ub_body(
                    crate::units::uu_body::EE_UNITS_UB_DO_SPACE_ENERGY_WALL,
                    a,
                    0,
                    0,
                    0,
                    0,
                );
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_SCALED_COST => {
                let player = rec::unit_player_handle(a);
                let node = crate::tech::tree_objects::from_handle(b as i64).expect("a live tech node");
                let cost = (crate::host::game().ee_gamecpp_tech_obj_cost)(node, io.i[0] as u32 as i32, 0x20, 1.0);
                crate::units::host_fwd::with_player(player, |pl| {
                    pl.computer.as_deref().map_or(cost, |cp| cp.fields.scale_cost(cost))
                })
                .unwrap_or(cost) as i64
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_CP_ACTIVE_GROUP => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe {
                    ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(
                        crate::units::player_objects::objects_of(a) as usize,
                    )
                }
                .mActiveGroup
                .raw() as i64
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_WORK_TIME_FACTOR => {
                io.f[0] = crate::units::host_fwd::game_variant_fields().mWorkTimeFactor;
                0
            }
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_HIGH_TECH_TOOLS => {
                let epoch = crate::units::host_fwd::player_epoch(rec::unit_player_handle(a));
                crate::units::host_fwd::epoch_high_tech_tools(epoch)
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_POST_UNLOAD_CLASS => {
                crate::units::host_fwd::preload_post(
                    0x409,
                    rec::unit_player_handle(a),
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(rec::class(a) as usize) }
                        .mUnitType as i32,
                );
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_SOUND_GET => {
                (crate::host::game().ee_units_snd_get)(io.i[0] as i32 as u32) as usize as i64
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_SOUND_PLAY => {
                (crate::host::game().ee_units_snd_play)(a, io.f[0], io.f[1], io.f[2]);
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_SOUND_PLAY_PLAIN => {
                (crate::host::game().ee_units_snd_play)(a, 1.0, 0.0, 1.0);
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_PLAY_SAMPLE => {
                (crate::host::game().ee_units_snd_play_sample)(a, 0.0, 0.0, 1.0, true, false);
                0
            }
            crate::units::goal_split::EE_UNITS_GOAL_HOST_X_TELL_GROUP => {
                let active_group = read_unit(a, |u| u.complex.mActiveGroup).flatten();
                let at = [io.f[0], io.f[1], io.f[2]];
                crate::units::group_host::ee_units_group_tell(
                    p(active_group.map_or(0, crate::ids::GroupId::to_raw)).cast(),
                    a as usize as *mut _,
                    at,
                );
                0
            }
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_DEREFERENCE => {
                crate::units::cu_fwd_view::unit_dereference(a);
                0
            }
            crate::units::rust_goal::EE_UNITS_GOAL_HOST_PLAYER_GROUP => {
                crate::units::player_body::game::ee_units_player_body(
                    crate::units::cu_fwd_view::owner(a) as usize as *mut std::ffi::c_void,
                    crate::units::player_body::EE_UNITS_PLAYER_DO_PATROL_GROUP,
                    b as u32 as u64,
                    0,
                    0,
                    0.0,
                )
            }
            EE_UNITS_GOAL_HOST_FACES_TARGET => {
                i64::from(crate::units::ucn_noted::ee_units_ucn_faces_target(class_of(a), a, b, false))
            }
            EE_UNITS_GOAL_HOST_FACES_POINT => {
                i64::from(crate::units::ucn_noted::ee_units_ucn_faces_point(class_of(a), a, io.f[0], io.f[1], false))
            }
            // `gContinentManager.GetPathAreaAt(unit)`
            EE_UNITS_GOAL_HOST_X_PATH_AREA_AT => {
                let r = crate::astar::world_view::cm()?;
                r.unit_area_at(crate::astar::cm_queries::CmArea::PathArea, a) as i64
            }
            // `FindUnloadTiles(unit, &tiles[0], &tiles[1], &tiles[2], &tiles[3])` (the tiles at `text`)
            EE_UNITS_GOAL_HOST_X_TRANSPORT_UNLOAD_TILES | EE_UNITS_GOAL_HOST_X_AIRPLANE_UNLOAD_TILES => {
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                let t = unsafe { mut_at::<[[i32; 2]; 4]>(io.text as usize) };
                let [dest, ref mut out_unload, ref mut out_first, ref mut out_tile] = *t;
                crate::units::ucn_noted::ee_units_ucn_unload_tiles(
                    class_of(a),
                    a,
                    dest,
                    out_unload,
                    out_first,
                    out_tile,
                );
                0
            }
            EE_UNITS_GOAL_HOST_FIND_STORAGE => {
                crate::units::ucn_noted::ee_units_ucn_find_storage(class_of(a), a, io.i[0] != 0) as i64
            }
            EE_UNITS_GOAL_HOST_X_FIND_ACTION => find_action(class_of(a), io.i[0]) as i64,
            // units round 21 (fork B): GoalOp's one-call statements and record reads
            goal_split::EE_UNITS_GOAL_HOST_X_FIND_COMPLEX => {
                game_hooks::world_unit_of_kind(a as u32 as u32, kinds::EE_OBJECT_KIND_COMPLEX_UNIT) as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_FIND_PLAIN => game_hooks::world_unit(a as u32 as u32) as i64,
            goal_split::EE_UNITS_GOAL_HOST_X_CALAMITY_TARGET_KIND => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let class_enum = unsafe { ref_at::<EeCalamityClassFields>(a as usize) }.mClassEnum as i32;
                crate::tech::calamity_class::ee_calamity_class_target_kind(class_enum) as i32 as i64
            }
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            goal_split::EE_UNITS_GOAL_HOST_X_CALAMITY_COST => {
                unsafe { ref_at::<EeCalamityClassFields>(a as usize) }.mCost as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_CALAMITY_RANGE => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<EeCalamityClassFields>(a as usize) }.mRange as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_IN_CONTACT_RANGE => {
                i64::from(crate::combat::cg_query::cgq_in_contact_range(a, b, io.f[0]))
            }
            goal_split::EE_UNITS_GOAL_HOST_X_CAN_MOVE_ON_TERRAIN => {
                let t = rec::read_token();
                let stats = rec::unit_view(&t, a).and_then(|u| u.stats());
                let Some(class) = rec::class_view(&t, rec::unit_class_handle(a)) else { return Some(0) };
                let ok = crate::units::cls_answers::ee_units_cls_can_move_on_terrain(
                    class.fields().get(),
                    stats.map(|s| s.fields().get()),
                    io.i[0] as i32,
                );
                i64::from(ok != 0)
            }
            goal_split::EE_UNITS_GOAL_HOST_X_FIND_NEARBY_TARGET => {
                let w = crate::units::uu_body::EE_UNITS_UB_DO_FIND_NEARBY_TARGET;
                crate::units::uu_body::game::ee_units_ub_body(w, a, 0, 0, 0, 0)
            }
            goal_split::EE_UNITS_GOAL_HOST_X_IS_TRANSPORT => i64::from(crate::units::uc_is::ee_units_uc_is(
                class_of(a),
                crate::units::uc_is::EE_UNITS_UC_IS_TRANSPORT,
            )),
            goal_split::EE_UNITS_GOAL_HOST_X_TRANSPORT_CAN_UNLOAD_AT => {
                let (x, y) = (io.i[0] as i32 as i32, io.i[1] as i32 as i32);
                i64::from(crate::units::ucn_noted::ee_units_ucn_can_unload_at(class_of(a), a, x, y))
            }
            goal_split::EE_UNITS_GOAL_HOST_X_TILE_FREE => {
                let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_TILE_FREE;
                let (x, y) = (io.i[0] as i32 as u32 as i64, io.i[1] as i32 as u32 as i64);
                let r = crate::units::uc_rest::game::call(w, (0, a), (0, x, y));
                i64::from(r != 0)
            }
            // `FindUnloadNear(unit, unit->GetCargo(0), &tiles[0], &tiles[1], &tiles[2])` (the tiles at `text`)
            goal_split::EE_UNITS_GOAL_HOST_X_CAN_UNLOAD_NEAR => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let t = unsafe { ref_at::<[[i32; 2]; 3]>(io.text as usize) };
                let cargo = rec::with_unit(a, |u| u.complex.mCargo[0]).map_or(0, rec::unit_handle);
                let ok = crate::units::ucn_noted::ee_units_ucn_can_unload_near(class_of(a), a, cargo, t[0], t[1], t[2]);
                i64::from(ok)
            }
            rust_goal::EE_UNITS_GOAL_HOST_UNLOAD_AT => {
                let row = crate::units::cls_dispatch::EE_UNITS_BODY_UNLOAD_AT;
                let (x, y) = (io.i[0] as i32 as i64, io.i[1] as i32 as i64);
                crate::units::uck_dispatch::game::run_dispatch(row, (class_of(a), a), (0, x, y), None);
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_NO_WAYPOINTS => i64::from(waypoint_count(a) == 0),
            goal_split::EE_UNITS_GOAL_HOST_X_TRANSPORT_CAN_LOAD => {
                i64::from(crate::units::ucn_noted::ee_units_ucn_can_load(class_of(a), a, b))
            }
            goal_split::EE_UNITS_GOAL_HOST_X_GROUP_NUM_UNITS => {
                crate::units::group_host::ee_units_group_len(a as usize as *mut _) as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_GROUP_CLEAR => {
                crate::units::group_host::ee_units_group_do(a as usize as *mut _, 2, null_mut());
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_CITIZEN_FIND_STORAGE => {
                crate::units::ucn_noted::ee_units_ucn_find_storage(class_of(a), a, io.i[0] != 0) as i64
            }
            rust_goal::EE_UNITS_GOAL_HOST_NEXT_TREE => {
                crate::units::uu_gather_tree::game::ee_units_gather_next_tree(a, b) as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_SET_ATTACK_GOAL => {
                let goal = crate::units::uai_fwd_view::new_attack(a, b, io.i[0] != 0);
                crate::units::goals::ee_units_unit_set_goal(a, goal as u64, true, 0);
                0
            }
            // `mWaypoints.back().mLocation` into `f[0..3]`
            rust_goal::EE_UNITS_GOAL_HOST_LAST_WAYPOINT => {
                let loc = read_unit(a, |u| u.waypoints.as_deref().and_then(|w| w.back().map(|wp| wp.location)))
                    .flatten()
                    .expect("the unit's path has a last waypoint");
                io.f[..3].copy_from_slice(&loc);
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_CHECK_BUTTONS => {
                let w = crate::units::player_rest::EE_UNITS_PLAYER_REST_MEDIA_CHECK;
                crate::units::player_rest::game::ee_units_player_rest(p(a), w, io.i[0] as i32 as u64, 1, 0);
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_LOAD_CLASS_MEDIA => {
                let w = crate::units::player_rest::EE_UNITS_PLAYER_REST_MEDIA_CHECK;
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let kind = unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(rec::class(b) as usize)
                }
                .mUnitType as u64;
                crate::units::player_rest::game::ee_units_player_rest(p(cu_fwd_view::owner(a)), w, kind, 0, 0);
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_LOAD_MEDIA => {
                let w = crate::units::unit_calls::EE_UNITS_VC_LOAD_MEDIA;
                crate::units::unit_calls::game::ee_units_unit_call(w, p(a), 0, 0, 0, 0);
                0
            }
            rust_goal::EE_UNITS_GOAL_HOST_NEAREST_SITE => {
                let w = crate::units::player_body::EE_UNITS_PLAYER_DO_NEAREST_SITE;
                crate::units::player_body::game::ee_units_player_body(p(cu_fwd_view::owner(a)), w, a, 0, 0, 0.0)
            }
            rust_goal::EE_UNITS_GOAL_HOST_CAN_PRODUCE => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let tech = unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(rec::class(b) as usize)
                }
                .mTechnology;
                let owner = p(cu_fwd_view::owner(a));
                let ok =
                    crate::units::player_kind::ee_units_player_can_produce(owner, tech, 0x20, 1, true, 3, null_mut());
                i64::from(ok)
            }
            // units round 21 (fork G): `EEPlayerRefs(a->mPlayer)`'s CAN_AFFORD_REPAIR of target b for unit a
            rust_goal::EE_UNITS_GOAL_HOST_CAN_AFFORD_REPAIR => {
                let Some(refs) = crate::units::player::refs_of(cu_fwd_view::owner(a)) else { return Some(0) };
                let k = crate::units::player_econ::EE_UNITS_ECON_CAN_AFFORD_REPAIR;
                let i = io.i[0] as u32 as i64;
                let r = crate::units::player_econ::game::ee_units_player_econ(
                    &refs,
                    k,
                    p(b),
                    a as i64,
                    i,
                    0,
                    0,
                    0,
                    0.0,
                    null_mut(),
                );
                i64::from(r != 0)
            }
            rust_goal::EE_UNITS_GOAL_HOST_PAY => {
                crate::units::player_kind::ee_units_player_pay(p(a), p(b), 0x20, io.f[0]);
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_ADD_RESOURCE => {
                let (i, n) = (io.i[0] as u32 as i32, io.i[1] as i32);
                crate::units::player_kind::ee_units_player_add_resource(p(cu_fwd_view::owner(a)), i, n);
                0
            }
            // `ee_units_eu_take_hit(a, b, UMFloatToLong(b->mStats->mAttack), 0, 1)`
            rust_goal::EE_UNITS_GOAL_HOST_TAKE_HIT => {
                let damage =
                    ee_base::math::um::lrintf(rec::with_unit_stats(b, |s| s.mAttack).unwrap_or(0.0)) as i32 as i64;
                crate::units::eu_hit::game::ee_units_eu_take_hit(p(a), p(b), damage, 0, 1);
                0
            }
            rust_goal::EE_UNITS_GOAL_HOST_IN_WORK_REACH => i64::from(crate::combat::cg_query::cgq_in_work_reach(a, b)),
            crate::combat::goal_objects::EE_COMBAT_G_CAN_REACH_TILE => {
                let w = crate::units::cu_world::EE_UNITS_CU_DO_CAN_REACH_TILE;
                let (x, y) = (io.i[0] as i32 as i64, io.i[1] as i32 as i64);
                i64::from(crate::units::cu_body::game::ee_units_cu_body(w, p(a), x, y, 0) != 0)
            }
            crate::combat::goal_dispatch::EE_COMBAT_G_STEP => {
                crate::combat::cg_goal::game::ee_units_cg_step(io.i[0] as i32, a, io.i[2] as u64, io.i[1] as u64);
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_NOTICE_FOREIGN_UNIT => {
                crate::units::uai_fwd_view::notice_foreign(cu_fwd_view::owner(a), b);
                0
            }
            // `EEReplaceUnit(a, a->mPlayer->mPlayerID, class b)`
            goal_split::EE_UNITS_GOAL_HOST_X_REPLACE_UNIT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let id = unsafe {
                    ref_at::<crate::world::player_fields::EeUnitsRtsPlayerFields>(crate::world::player_fields::rts_of(
                        cu_fwd_view::owner(a),
                    ) as usize)
                }
                .mPlayerID as i64;
                crate::units::uu_body::game::ee_units_ub_body(
                    crate::units::uu_body::EE_UNITS_UB_DO_REPLACE_UNIT,
                    a,
                    b,
                    id,
                    0,
                    0,
                );
                0
            }
            goal_split::EE_UNITS_GOAL_HOST_X_IS_HUMAN => cu_fwd_view::human(cu_fwd_view::owner(a)),
            goal_split::EE_UNITS_GOAL_HOST_X_AREA_RANDOM_POINT => {
                let at = crate::cp::town_game::ee_cp_area_random_point(p(a));
                io.i[0] = at.mX as i32 as i64;
                io.i[1] = at.mY as i32 as i64;
                0
            }
            // `gSpaceUnloadSoundID` (0x4c8fa8, the teleporter's unload sound: never written)
            goal_split::EE_UNITS_GOAL_HOST_X_SPACE_UNLOAD_SOUND => 498,
            goal_split::EE_UNITS_GOAL_HOST_X_SOUND_PARAMETERS => {
                let [f0, f1, f2, ..] = &mut io.f;
                crate::units::uck_dispatch::game::ee_units_uck_sound(p(class_of(a)), p(a), p(b), f0, f1, f2);
                0
            }
            // container `b`'s transport class's `FindBoardingLocation(a, b, f[0..3], &f[3..6])`
            crate::units::goal_more::EE_UNITS_GOAL_HOST_X_BOARDING_FIND => {
                let at = [io.f[0], io.f[1], io.f[2]];
                let mut out = [io.f[3], io.f[4], io.f[5]];
                crate::units::ucn_noted::ee_units_ucn_boarding_location(class_of(b), a, b, &at, &mut out);
                io.f[3..6].copy_from_slice(&out);
                0
            }
            crate::combat::goal_heal::EE_COMBAT_G_CAN_HEAL => {
                i64::from(crate::units::uu_fill::game::ee_units_lf_can_heal(a, io.i[0] as u64) != 0)
            }
            // units round 21 (fork E): the shared lists (EEUnitAI.cpp's sGoalUnits, sGoalComplexes, sGoalTiles until
            // then) and the members handed them
            gm::EE_UNITS_GOAL_HOST_X_UNITS_CLEAR => {
                GOAL_UNITS.with_borrow_mut(Vec::clear);
                0
            }
            gm::EE_UNITS_GOAL_HOST_X_UNITS_PUSH => {
                GOAL_UNITS.with_borrow_mut(|u| u.push(b));
                0
            }
            gm::EE_UNITS_GOAL_HOST_X_COMPLEXES_CLEAR => {
                GOAL_COMPLEXES.with_borrow_mut(Vec::clear);
                0
            }
            gm::EE_UNITS_GOAL_HOST_X_COMPLEXES_PUSH => {
                GOAL_COMPLEXES.with_borrow_mut(|u| u.push(b));
                0
            }
            gm::EE_UNITS_GOAL_HOST_X_NEXT_RESOURCE => {
                let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_FIND_NEXT_RESOURCE;
                let units = GOAL_UNITS.with_borrow(Vec::clone);
                let (class, i0) = (class_of(a), io.i[0] as i32 as i64);
                with_units_vector(&units, |v| crate::units::uc_rest::game::call(w, (class, a), (b, i0, v as i64)))
            }
            gm::EE_UNITS_GOAL_HOST_X_RESOURCE_OF_KIND => {
                let units = GOAL_UNITS.with_borrow(Vec::clone);
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let category = unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(rec::class(a) as usize)
                }
                .mCategory as u32;
                let (wanted, range, kind, farms) =
                    (io.i[3] as u64, io.i[0] as i32 as i32, io.i[1] as u32, io.i[2] != 0);
                with_units_vector(&units, |v| {
                    crate::units::ucn_noted::ee_units_ucn_resource_of_kind(
                        class_of(a),
                        category,
                        a,
                        b,
                        wanted,
                        range,
                        kind,
                        v,
                        farms,
                    )
                }) as i64
            }
            gm::EE_UNITS_GOAL_HOST_X_TILES_CLEAR => {
                GOAL_TILES.with_borrow_mut(Vec::clear);
                0
            }
            gm::EE_UNITS_GOAL_HOST_X_SURROUNDING_FILL => {
                GOAL_TILES.set(crate::units::uu_host::surrounding_tiles_of(class_of(a), a, 1));
                0
            }
            gm::EE_UNITS_GOAL_HOST_X_TILES_COUNT => GOAL_TILES.with_borrow(Vec::len) as i64,
            gm::EE_UNITS_GOAL_HOST_X_TILE_X => GOAL_TILES.with_borrow(|t| t[io.i[0] as usize][0]) as i64,
            gm::EE_UNITS_GOAL_HOST_X_TILE_Y => GOAL_TILES.with_borrow(|t| t[io.i[0] as usize][1]) as i64,
            goal_split::EE_UNITS_GOAL_HOST_X_FIND_RENDEZVOUS => {
                let units = GOAL_COMPLEXES.with_borrow(Vec::clone);
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                let [ref mut out_transport, ref mut out_unit] = *unsafe { mut_at::<[[i32; 2]; 2]>(io.text as usize) };
                let class = class_of(a);
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let cat = unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(rec::class(a) as usize)
                }
                .mCategory as u32;
                let class = if kinds::class_kinds_of(cat) & kinds::EE_CLASS_KIND_TRANSPORT != 0 { class } else { 0 };
                crate::units::ucn_noted::ee_units_ucn_rendezvous_tiles(class, &units, a, out_transport, out_unit);
                0
            }
            // `gWorld.mMap`'s `GetTile(i[0], i[1])`, `IsEdgeTile(i[0], i[1])`, `mL195614`, `mL195610`
            goal_split::EE_UNITS_GOAL_HOST_X_MAP_TILE => {
                let (x, y) = (io.i[0] as i32 as i64, io.i[1] as i32 as i64);
                world_map(|m| m.tile(x, y).map_or(0, |t| t.handle()) as i64)
            }
            goal_split::EE_UNITS_GOAL_HOST_X_EDGE_TILE => {
                let (x, y) = (io.i[0] as i32, io.i[1] as i32);
                map_rts().map_or(0, |m| {
                    let h = m.mL195610;
                    i64::from(x + y == m.mL195608 || y - x == h || x + y == m.mL19560C || x - y == h)
                })
            }
            goal_split::EE_UNITS_GOAL_HOST_X_MAP_L195614 => map_rts().map_or(0, |m| m.mL195614 as i64),
            goal_split::EE_UNITS_GOAL_HOST_X_MAP_L195610 => map_rts().map_or(0, |m| m.mL195610 as i64),
            rust_goal::EE_UNITS_GOAL_HOST_GATE_SIDE_PART => i64::from(crate::combat::cg_context::side_part(a)?),
            rust_goal::EE_UNITS_GOAL_HOST_GENERATE => {
                io.f[0] = crate::units::uc_view::physics_generate();
                0
            }
            // area `a`'s `GetHullBounds()`' sides (its record is its first base); `GetContinentAt(a)` as an area
            goal_split::EE_UNITS_GOAL_HOST_X_AREA_TOP => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::astar::area::EeAStarAreaRecord>(a as usize) }.hull_bounds.top as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_AREA_BOTTOM => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::astar::area::EeAStarAreaRecord>(a as usize) }.hull_bounds.bottom as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_AREA_LEFT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::astar::area::EeAStarAreaRecord>(a as usize) }.hull_bounds.left as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_AREA_RIGHT => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::astar::area::EeAStarAreaRecord>(a as usize) }.hull_bounds.right as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_CONTINENT_AT => crate::units::host_fwd::cm().unit_continent_at(a) as i64,
            goal_split::EE_UNITS_GOAL_HOST_X_TILE_VISIBLE => {
                i64::from(tile_visible_to(b, crate::units::rec::unit_player_handle(a)))
            }
            goal_split::EE_UNITS_GOAL_HOST_X_SPACE_MAP => crate::units::host_fwd::is_space_map(),
            // player a's event at unit b's tile, text i[0]
            goal_split::EE_UNITS_GOAL_HOST_X_ADD_EVENT => {
                let (tx, ty) = rec::with_unit(b, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0));
                crate::units::host_fwd::add_event(a, tx, ty, crate::units::host_fwd::NO_SOURCE, 2, io.i[0] as i32)
            }
            // the calamity manager's class of the enum i[0]
            goal_split::EE_UNITS_GOAL_HOST_X_CALAMITY_CLASS_OF => {
                (crate::host::game().ee_units_g_calamity_class)(io.i[0] as u32) as usize as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_MAP_WIDTH => crate::units::host_fwd::map_size(0),
            goal_split::EE_UNITS_GOAL_HOST_X_MAP_HEIGHT => crate::units::host_fwd::map_size(1),
            goal_split::EE_UNITS_GOAL_HOST_X_FIND_LOADED_GHOST => {
                crate::units::host_fwd::find_loaded_ghost(a as u32) as i64
            }
            goal_split::EE_UNITS_GOAL_HOST_X_FIND_LOADED_GHOST_UNIT => {
                (crate::host::game().ee_gamecpp_find_loaded_ghost_unit)(a as u32) as usize as i64
            }
            _ => return None,
        })
    }
}

use crate::units::goal_more as gm;

/// `tile->IsVisibleTo(player)` (EEARust.cpp's body): the player's visibility count of the tile above 0, or the player
/// sees everything.
pub(crate) fn tile_visible_to(tile: u64, player: u64) -> bool {
    crate::units::cu_view::tile_seen(tile, player, 0)
}

/// `gWorld.mMap`'s engine record, copied (None: no map)
fn map_rts() -> Option<crate::world::map_fields::EeUnitsRtsMapFields> {
    crate::units::host_fwd::with_map(|m| m.rts)
}

/// `f` on `gWorld.mMap` (the world's live map: a goal body runs with the world held)
pub(crate) fn world_map(f: impl FnOnce(crate::world::MapView<'_>) -> i64) -> i64 {
    crate::units::goal_obj::with_world_read(|t| crate::world::WorldView::global(t).and_then(|w| w.map()).map_or(0, f))
}
use crate::units::uu_host::with_units_vector;

thread_local! {
    /// The goals' shared lists (EEUnitAI.cpp's statics until units round 21): the units, the complex units, the tiles.
    static GOAL_UNITS: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
    static GOAL_COMPLEXES: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
    static GOAL_TILES: std::cell::RefCell<Vec<crate::units::uu_tiles::Tile>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// The tree gathering's locals (EEUnitAI.cpp's statics until units round 21): the free spot asked, the units in
    /// the radius, the tile line and its target.
    static GT_SPOT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    static GT_UNITS: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
    static GT_TILES: std::cell::RefCell<Vec<[i32; 2]>> = const { std::cell::RefCell::new(Vec::new()) };
    static GT_TARGET: std::cell::Cell<[i32; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// The answer of the tree gathering's host's statement `op` when its member's body is Rust (None: the C++ host's).
///
/// # Safety
/// As the host's: `a` a live unit, `b` a resource.
pub(crate) fn gt_fwd(op: i32, a: u64, b: u64, c: i64, d: i64, f: &[f32; 4]) -> Option<i64> {
    use crate::units::uu_gather_tree::*;
    Some(match op {
        // units round 21 (fork B): the free spot, the units in the radius and the tile line (EEUnitAI.cpp's
        // sGtSpot, sGtUnits, sGtTiles and sGtTarget)
        EE_UNITS_GT_FREE_SPOT => {
            let mut spot = GT_SPOT.get();
            let r = crate::units::uu_ffi::spot(1, a, b, &mut spot);
            GT_SPOT.set(spot);
            i64::from(r)
        }
        EE_UNITS_GT_UNITS_IN_RADIUS => {
            let units = crate::units::uu_ffi::units_in_radius(f[0], f[1], f[2]);
            let n = units.len() as i32 as i64;
            GT_UNITS.set(units);
            n
        }
        EE_UNITS_GT_LIST_UNIT => GT_UNITS.with_borrow(|u| u[c as usize]) as i64,
        EE_UNITS_GT_LINE_CLEAR => {
            GT_TILES.with_borrow_mut(Vec::clear);
            0
        }
        EE_UNITS_GT_LINE_TARGET => {
            GT_TARGET.set([c as i32, d as i32]);
            0
        }
        EE_UNITS_GT_LINE_TILES => {
            let tiles = ee_base::math::u2d::line_tiles([c as i32, d as i32], GT_TARGET.get(), 1.0);
            let n = tiles.len() as i64;
            GT_TILES.set(tiles);
            n
        }
        EE_UNITS_GT_LINE_TILE => {
            let [x, y] = GT_TILES.with_borrow(|t| t[c as usize]);
            ((u64::from(y as u32) << 32) | u64::from(x as u32)) as i64
        }
        EE_UNITS_GT_CAN_GATHER => i64::from(crate::units::eu_body::game::run_can_gather(
            (a, b),
            (c as i32 as i64, d as i32 as i64),
            (false, false),
        )),
        EE_UNITS_GT_IS_DROP_SITE => {
            let w = crate::units::uc_is::EE_UNITS_UC_IS_DROP_SITE;
            i64::from(crate::units::uc_is::ee_units_uc_is(class_of(a), w))
        }
        EE_UNITS_GT_HAS_GATHER_POINT => {
            i64::from(crate::units::ucn_noted::ee_units_ucn_has_gather_point(class_of(a), a, b))
        }
        _ => return None,
    })
}
