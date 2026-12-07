//! The update and `ActionChanged` hosts' operations that were one call of a Rust body (units round 15, fork D): each
//! was an `EEUpdateAct` case of EEUnitUpdate.cpp handing the context's class and unit to an `ee_units_*` export; the
//! host's table calls them here before the C++ host is asked (upd_entry.rs `act`). Each keeps the case's arguments
//! and its answer's conversion (`break`: 0).
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::actions::*;
use crate::units::cls_dispatch::*;
use crate::units::cu_life::*;
use crate::units::eu_body::*;
use crate::units::uc_anim::*;
use crate::units::uc_body::*;
use crate::units::uc_create::*;
use crate::units::uc_rest::*;
use crate::units::uca_air::*;
use crate::units::ucb_release::*;
use crate::units::ucg_ground::*;
use crate::units::ucg_sea::*;
use crate::units::uck_kinds::*;
use crate::units::ucp_people::*;
use crate::units::ucx_transports::*;
use crate::units::upd_entry::EeUnitsUpdateContext;
use crate::units::upd_split::*;
use crate::units::update::*;
use std::ffi::c_void;
use std::ptr::null_mut;

/// The operation `code` of the context's class and unit when it is one Rust call (None: the C++ host's).
pub(crate) fn upd_call(x: &mut EeUnitsUpdateContext, code: i32, a: i64, b: i64) -> Option<i64> {
    use crate::units::uc_create::game::call as uc;
    use crate::units::uca_air::game::{call as uca, landable_op_call};
    use crate::units::ucb_release::game::ee_units_ucb_call as ucb;
    use crate::units::ucp_people::game::ee_units_ucp_call as ucp;
    let (class, unit) = (x.mClass as *mut c_void, x.mUnit as *mut c_void);
    let (ch, uh) = (x.mClass as usize as u64, x.mUnit as usize as u64);
    // SAFETY: live class and unit handles on the simulation thread
    unsafe {
        Some(match code {
            EE_UNITS_UPD_WHEELS => {
                crate::units::ucg_sea::game::call(
                    EE_UNITS_UCG_DO_UPDATE_WHEELS,
                    [0, uh, 0],
                    [0, 0],
                    crate::units::ucg_sea::SeaArg::None,
                );
                0
            }
            EE_UNITS_UPD_ORBITALS => {
                crate::units::uc_rest::game::call(EE_UNITS_UC_DO_R_UPDATE_ORBITALS, (0, uh), (0, 0, 0));
                0
            }
            EE_UNITS_UPD_EFFECTS => {
                crate::units::uck_kinds::game::ee_units_uck_call(
                    EE_UNITS_UCK_DO_UPDATE_EFFECTS,
                    class,
                    unit,
                    0,
                    0,
                    0,
                    0.0,
                );
                0
            }
            EE_UNITS_UPD_RELOAD_TIMER => {
                ucp(EE_UNITS_UCP_DO_RELOAD_TIMER, null_mut(), unit, 0, 0);
                0
            }
            EE_UNITS_UPD_TARGET_SEARCH_TIMER => {
                ucp(EE_UNITS_UCP_DO_TARGET_SEARCH_TIMER, null_mut(), unit, 0, 0);
                0
            }
            EE_UNITS_UPD_HEAL_SEARCH_TIMER => {
                ucp(EE_UNITS_UCP_DO_HEAL_SEARCH_TIMER, null_mut(), unit, 0, 0);
                0
            }
            EE_UNITS_UPD_RESOURCES_ROTTING => {
                ucp(EE_UNITS_UCP_DO_RESOURCES_ROTTING, null_mut(), unit, 0, 0);
                0
            }
            EE_UNITS_UPD_UPDATE_CITIZEN => {
                ucp(EE_UNITS_UCP_DO_UPDATE_CITIZEN, class, unit, 0, 0);
                0
            }
            EE_UNITS_UPD_UPDATE_CONVERSION => {
                ucp(EE_UNITS_UCP_DO_UPDATE_CONVERSION, class, unit, 0, 0);
                0
            }
            EE_UNITS_UPD_CAMOUFLAGE_TIMER => {
                crate::units::cls_status_host::ee_units_st_camouflage(ch, uh);
                0
            }
            EE_UNITS_UPD_ANIMATE => uc(EE_UNITS_UC_DO_ANIMATE, [ch, uh, 0], [0, 0], None, None) as i32 as i64,
            EE_UNITS_UPD_FANATICISM_COLOR => {
                crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_UPDATE_FANATICISM_COLOR, unit, 0, 0, 0);
                0
            }
            EE_UNITS_UPD_FIRE_ON_ATTACK_FRAME => {
                uc(EE_UNITS_UC_DO_FIRE_ON_ATTACK_FRAME, [ch, uh, 0], [a as i32 as i64, b as i32 as i64], None, None);
                0
            }
            EE_UNITS_UPD_REGENERATE => {
                uc(EE_UNITS_UC_DO_REGENERATE, [ch, uh, 0], [0, 0], None, None);
                0
            }
            EE_UNITS_ACT_UNIT_DIED => {
                uc(EE_UNITS_UC_DO_UNIT_DIED, [ch, uh, 0], [0, 0], None, None);
                0
            }
            EE_UNITS_ACT_FIND_SAFE_LOCATION => {
                uc(EE_UNITS_UC_DO_FIND_SAFE_LOCATION, [ch, uh, 0], [0, 0], None, None);
                0
            }
            EE_UNITS_UPD_ANIMAL => {
                crate::units::uc_body::game::ee_units_uc_body(EE_UNITS_UC_DO_UPDATE_ANIMAL, class, unit);
                0
            }
            EE_UNITS_UPD_UPDATE_BUILDING => {
                crate::units::uc_body::game::ee_units_uc_body(EE_UNITS_UC_DO_UPDATE_BUILDING, class, unit);
                0
            }
            EE_UNITS_UPD_RESOURCE_UNIT => {
                crate::units::ucg_ground::game::ee_units_ucg_call(
                    EE_UNITS_UCG_DO_UPDATE_RESOURCE_UNIT,
                    class,
                    unit,
                    0,
                    0.0,
                );
                0
            }
            EE_UNITS_UPD_NEXT_FLIGHT_STATE => {
                crate::units::ucn_noted::ee_units_ucn_next_flight_state(ch, uh) as u32 as i64
            }
            EE_UNITS_UPD_UPDATE_ARMED => {
                ucb(EE_UNITS_UCB_DO_UPDATE_ARMED, [ch, uh, 0], [0, 0], None);
                0
            }
            EE_UNITS_ACT_RELEASE_UNIT => {
                ucb(EE_UNITS_UCB_DO_RELEASE_UNIT, [ch, uh, 0], [0, 0], None);
                0
            }
            EE_UNITS_UPD_DEPLETE_MINE => {
                let mine =
                    crate::units::rec::with_unit(uh, |u| crate::units::rec::unit_handle(u.complex.mMine)).unwrap_or(0);
                crate::units::eu_body::game::ee_units_eu_body(
                    EE_UNITS_EU_DO_DEPLETE_RESOURCE,
                    std::ptr::with_exposed_provenance_mut(mine as usize),
                    1,
                    0,
                    0,
                );
                0
            }
            EE_UNITS_ACT_ATTACKED => {
                crate::units::ucn_noted::ee_units_ucn_attacked(ch, uh);
                0
            }
            EE_UNITS_ACT_FLEE_ATTACKER => {
                crate::units::cls_move_host::ee_units_mv_flee_attacker(ch, uh);
                0
            }
            EE_UNITS_ACT_PATH_TO_GOAL => {
                crate::units::cls_move_host::ee_units_mv_path_to_goal(ch, uh);
                0
            }
            EE_UNITS_ACT_CALL_PARATROOP_PLANE => {
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    EE_UNITS_BODY_CALL_PARATROOP_PLANE,
                    class,
                    unit,
                    0,
                    0,
                    0,
                    null_mut(),
                );
                0
            }
            EE_UNITS_UPD_X_NEAREST_TARGET_BUILDING => {
                crate::units::ucn_noted::ee_units_ucn_nearest_target_building(ch, a as u64) as i64
            }
            EE_UNITS_ACT_RETURN_TO_AIRPORT => {
                uca(EE_UNITS_UCA_DO_AIR_ANIMAL_RETURN, [ch, uh], 0);
                0
            }
            EE_UNITS_UPD_X_AIR_ANIMAL_DEATH_ROLL => {
                uca(EE_UNITS_UCA_DO_AIR_ANIMAL_DEATH_ROLL, [ch, uh], 0);
                0
            }
            EE_UNITS_UPD_X_LANDABLE => {
                let mut slot = x.mAirport as usize as u64;
                let r = landable_op_call((ch, uh), a as i32, b, &mut slot);
                x.mAirport = std::ptr::with_exposed_provenance_mut(slot as usize);
                r
            }
            EE_UNITS_UPD_X_HELICOPTER_PATH => {
                uca(EE_UNITS_UCA_DO_HELICOPTER_PATH, [ch, uh], 0);
                0
            }
            EE_UNITS_ACT_AIR_ANIMAL_PATH => {
                uca(EE_UNITS_UCA_DO_AIR_ANIMAL_PATH, [ch, uh], 0);
                0
            }
            EE_UNITS_UPD_X_SPACESHIP_HOLDING => {
                uca(EE_UNITS_UCA_DO_SPACESHIP_HOLDING, [ch, uh], 0);
                0
            }
            EE_UNITS_ACT_FLY_OFF_MAP => {
                uca(EE_UNITS_UCA_DO_FLY_OFF_MAP, [ch, uh], 0);
                0
            }
            EE_UNITS_UPD_X_HELICOPTER_TRANSPORT_PATH => {
                crate::units::ucx_transports::game::ee_units_ucx_call(
                    EE_UNITS_UCX_DO_HELICOPTER_PATH,
                    class,
                    unit,
                    0,
                    0,
                    0,
                );
                0
            }
            EE_UNITS_UPD_X_HELICOPTER_PRIEST_PATH => {
                crate::units::uc_rest::game::call(EE_UNITS_UC_DO_R_HELICOPTER_PRIEST_PATH, (ch, uh), (0, 0, 0));
                0
            }
            EE_UNITS_ACT_CIRCLE_SIDE => {
                crate::units::cls_carrier_host::ee_units_cr_circle_side(uh);
                0
            }
            EE_UNITS_UPD_X_AIRPLANE_HOLDING => {
                crate::units::cls_carrier_host::ee_units_cr_holding_pattern(ch, uh);
                0
            }
            // units round 20 (fork C): the owner's members (player_kind.rs, group_host.rs) and the unit's Kill
            EE_UNITS_UPD_ADD_RESOURCE => {
                let owner = crate::units::cu_fwd_view::owner(uh) as usize as *mut c_void;
                crate::units::player_kind::ee_units_player_add_resource(owner, a as i32, b as i32);
                0
            }
            EE_UNITS_ACT_UNIT_GOAL_DONE => {
                crate::units::player_kind::unit_goal_done(crate::units::cu_fwd_view::owner(uh), uh);
                0
            }
            EE_UNITS_ACT_DESELECT => {
                crate::units::group_host::selection_call(
                    crate::units::cu_fwd_view::owner(uh),
                    7,
                    (uh, 0),
                    &[],
                    (false, false),
                );
                0
            }
            EE_UNITS_ACT_KILL => {
                use crate::units::unit_calls::{game::ee_units_unit_call, EE_UNITS_VC_KILL};
                ee_units_unit_call(EE_UNITS_VC_KILL, unit, i64::from(a != 0), 0, 0, 0);
                0
            }
            _ => return None,
        })
    }
}
