//! The next engine's host (ee_sim::ai next_game.rs `EE_AI_NEXT_HOST_*`; was EECPNext.cpp's `ee_ai_next_host`,
//! player/tech round 8): what the world views do not hold, answered over the Rust records and exports: a unit's
//! attack and move orders, the game log, the AI manifest, the computer player's own objects, the continent of a
//! unit, a tech node's scaled cost, the per-player state, and the units' sim hash. The C++'s free functions of the
//! next engine went with it (the seats' engine, sees_all and fills_garrison, the AI set from a lobby choice, the
//! save's bytes).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::{c_char, c_void, CStr, CString};

use ee_sim::ai::next_game::next_host::{
    EE_AI_NEXT_HOST_NEAREST_AREA, EE_AI_NEXT_HOST_SET_ATTACK, EE_AI_NEXT_HOST_SET_LOCATION,
    EE_AI_NEXT_HOST_SIM_CHECKSUM, EE_AI_NEXT_HOST_SIM_FIRST_UNIT, EE_AI_NEXT_HOST_SIM_INPUTS,
    EE_AI_NEXT_HOST_SIM_NEXT_UNIT, EE_AI_NEXT_HOST_SIM_SEED,
};
use ee_sim::ai::next_game::schedule::EE_AI_NEXT_HOST_GAME_LOG_TICK;
use ee_sim::ai::next_game::*;

use crate::cp_engine::{ee_cp_engine_by_choice, ee_cp_engine_by_id, ee_cp_engine_classic, EeCpAiEntry};
use crate::gamecpp::{h, O};

/// `kEECPEngineNext`: the computer player's engine kind of a seat with an AI (EeCpObjects::mEngine)
const ENGINE_NEXT: u8 = 1;
/// `kAIPathLandMass`
const PATH_LAND_MASS: i32 = 2;
/// `kGoalAttackUnit`
const GOAL_ATTACK_UNIT: u8 = 2;

/// The bytes of a manifest text.
///
/// # Safety
/// `text` holds `len` bytes (or `len` is 0).
unsafe fn text<'a>(text: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        // SAFETY: the caller's contract
        unsafe { std::slice::from_raw_parts(text, len) }
    }
}

/// An AI's id (`EECPAIID`).
///
/// # Safety
/// `entry` is a manifest entry (they live as long as the process).
unsafe fn entry_id<'a>(entry: *const EeCpAiEntry) -> &'a [u8] {
    // SAFETY: the caller's contract
    unsafe { text((*entry).id, (*entry).id_len) }
}

/// The computer player's objects (`mEngine`, `mNextState`, `mUnitsState`).
fn cp_objects(cp: *mut c_void) -> *mut ee_sim::cp::objects::EeCpObjects {
    ee_sim::cp::objects::objects_of(cp as u64)
}

/// `EECPNextSetAI`: the computer player's AI id (its state made when missing).
pub fn set_ai(cp: *mut c_void, ai: &[u8]) {
    next_state_set_ai(ee_sim::ai::CpHandle::from_ptr(cp), ai);
}

/// The manifest entry of the seat's AI (null: none).
fn engine_entry(cp: *mut c_void) -> *const EeCpAiEntry {
    let ai = engine_ai(cp);
    // SAFETY: the id's bytes (an empty id is in no manifest)
    unsafe { ee_cp_engine_by_id(ai.as_ptr(), ai.len()) }
}

/// `EECPEngineSeesAll`: whether the seat's AI declares "sees_all" in the manifest.
pub fn ee_cp_engine_sees_all(cp: *mut c_void) -> bool {
    let e = engine_entry(cp);
    // SAFETY: a manifest entry
    !e.is_null() && unsafe { (*e).sees_all }
}

/// `EECPEngineFillsGarrison`: whether the seat's AI declares "fills_garrison" in the manifest.
pub fn ee_cp_engine_fills_garrison(cp: *mut c_void) -> bool {
    let e = engine_entry(cp);
    // SAFETY: a manifest entry
    !e.is_null() && unsafe { (*e).fills_garrison }
}

/// `EECPEngineSet`: a computer player's AI from a resolved lobby choice (classic or 2 + k; none: the seat stands
/// idle, ee_ai_next_prepare logs it).
pub fn engine_set(cp: *mut c_void, choice: u64) {
    // SAFETY: the live computer player's record
    unsafe { (*cp_objects(cp)).mEngine = ENGINE_NEXT };
    let e = ee_cp_engine_by_choice(choice);
    // SAFETY: a manifest entry
    let ai = if e.is_null() { b"none".to_vec() } else { unsafe { entry_id(e) }.to_vec() };
    set_ai(cp, &ai);
}

/// A computer player's AI for a scenario, a campaign or the editor's test: the seat starts its new AI with no state
/// from the map it was saved in (a scenario file can carry the editor's previous test's state).
pub fn engine_set_fresh(cp: *mut c_void, choice: u64) {
    // the old AI's next state (its script and memory) and per-unit state are not the new AI's
    ee_sim::ai::reset_cp_states(cp as u64);
    engine_set(cp, choice);
}

/// The manifest's "classic" AI's id (None: the manifest has none).
pub fn classic_ai_id() -> Option<Vec<u8>> {
    let e = ee_cp_engine_classic();
    // SAFETY: a manifest entry
    (!e.is_null()).then(|| unsafe { entry_id(e) }.to_vec())
}

/// `EECPEngineLog("%s", text)`: the engine's log line (at most 899 bytes, as the C++'s 900-byte buffer).
pub fn engine_log(line: &str) {
    engine_log_bytes(line.as_bytes());
}

fn engine_log_bytes(bytes: &[u8]) {
    let line = CString::new(&bytes[..bytes.len().min(899)]).unwrap_or_default();
    // SAFETY: a NUL-ended text
    unsafe { crate::cp_engine::ee_cp_engine_log(line.as_ptr()) };
}

/// `gPhysics` (0 without one).
fn physics() -> usize {
    crate::gamecpp::globals::get!(gPhysics) as usize
}

/// The host of the next engine: one operation of next_game.rs's `EE_AI_NEXT_HOST_*` (0 for an unknown one).
///
/// # Safety
/// The operation's objects are live; `out` is its record (or null).
pub unsafe fn ee_ai_next_host(op: i32, me: *mut c_void, a: i64, b: i64, c: i64, out: *mut c_void) -> i64 {
    // SAFETY (every arm): the engine hands live objects of the operation, on the simulation thread
    unsafe {
        match op {
            EE_AI_NEXT_HOST_SET_ATTACK => {
                let goal = ee_sim::units::goal_calls::ee_units_goal_new_call(
                    GOAL_ATTACK_UNIT,
                    false,
                    ee_sim::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK,
                    a as u64,
                    b as u64,
                    0,
                    0,
                    0,
                );
                ee_sim::units::goals::ee_units_unit_set_goal(a as u64, goal as u64, false, 0);
                0
            }
            EE_AI_NEXT_HOST_SET_LOCATION => {
                let goal = ee_sim::units::goal_calls::ee_units_goal_new_location(
                    true, b as f32, c as f32, 0.0, true, false, 0.0, false, 0,
                );
                ee_sim::units::goals::ee_units_unit_set_goal(a as u64, goal as u64, false, 0);
                0
            }
            EE_AI_NEXT_HOST_GAME_LOG_ON => i64::from(crate::game_log::ee_game_log_on()),
            EE_AI_NEXT_HOST_GAME_LOG => {
                crate::game_log::ee_game_log_line(core::ptr::with_exposed_provenance::<c_char>(a as usize));
                0
            }
            EE_AI_NEXT_HOST_SIM_MODE => i64::from(ee_base::plat_core::sim::gPlatSimMode.get() != 0),
            EE_AI_NEXT_HOST_ENGINE_LOG => {
                engine_log_bytes(CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a as usize)).to_bytes());
                0
            }
            EE_AI_NEXT_HOST_GAME_SEED => crate::gamecpp::records::user_interface().mRandomSeed as i64,
            EE_AI_NEXT_HOST_CLASSIC_AI => {
                let e = ee_cp_engine_classic();
                if e.is_null() {
                    return 0;
                }
                let id = entry_id(e);
                ee_ai_next_append(out, id.as_ptr(), id.len());
                1
            }
            EE_AI_NEXT_HOST_AI_SCRIPT => {
                let id = CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a as usize)).to_bytes();
                let e = ee_cp_engine_by_id(id.as_ptr(), id.len());
                if e.is_null() {
                    return 0;
                }
                let script = text((*e).script, (*e).script_len);
                ee_ai_next_append(out, script.as_ptr(), script.len());
                1
            }
            EE_AI_NEXT_HOST_PENDING_EPOCH => ee_sim::cp::player_game::ee_cp_pl_pending_epoch(me as u64) as i64,
            EE_AI_NEXT_HOST_RC_COUNT => (*crate::gamecpp::records::cp_fields(me as usize)).lists().centers.len() as i64,
            EE_AI_NEXT_HOST_RESOURCE_USERS => crate::gamecpp::world::ee_gamecpp_world_resource_users(
                std::ptr::null_mut(),
                core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                0,
            ) as i64,
            EE_AI_NEXT_HOST_CONTINENT_OF => {
                ee_sim::astar::world_view::cm().map_or(0, |r| i64::from(r.unit_region_id(a as u64, PATH_LAND_MASS)))
            }
            EE_AI_NEXT_HOST_NEAREST_AREA => ee_sim::units::player_rest::game::ee_units_player_rest(
                core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_NEAREST_AREA,
                1,
                b as i32 as i64,
                c as i32 as i64,
            ),
            EE_AI_NEXT_HOST_UNIT => crate::rts::world::g_world_unit(a as u32) as i64,
            EE_AI_NEXT_HOST_NODE_COST => {
                let cost = crate::tech_tree::objects::ee_gamecpp_tech_obj_cost(
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    b as i32,
                    c as i32,
                    1.0,
                );
                // ScaleCost: the computer player's (EEComputerPlayer::ScaleCost)
                (*crate::gamecpp::records::cp_fields(me as usize)).scale_cost(cost) as i64
            }
            EE_AI_NEXT_HOST_STATE => next_state_get(me) as usize as i64,
            EE_AI_NEXT_HOST_DEBUG_OUT => {
                h(O::DuDebugOut, 0, &[a]);
                0
            }
            EE_AI_NEXT_HOST_CITIZEN_QUEUE => ee_sim::units::cu_body::game::citizen_queue_len(a as u64),
            EE_AI_NEXT_HOST_IS_HUMAN => {
                i64::from(!(*ee_sim::units::player_objects::objects_of(a as u64)).mHumanPlayer.is_null())
            }
            EE_AI_NEXT_HOST_GAME_LOG_TICK => {
                crate::game_log::ee_game_log_tick(a as u32);
                0
            }
            // the sim hash: the world's unit chain (`mUnits.mFirst`, a unit's `mTileNode->mNext`), a unit's
            // `GetChecksum(3)` (EEUnit's 0, EEComplexUnit's the cu body's), the shared random's seed, the inputs
            EE_AI_NEXT_HOST_SIM_FIRST_UNIT => crate::gamecpp::records::world_units_first() as i64,
            EE_AI_NEXT_HOST_SIM_NEXT_UNIT => crate::gamecpp::records::unit_tile_next(a as usize) as i64,
            EE_AI_NEXT_HOST_SIM_CHECKSUM => {
                if crate::gamecpp::records::rts(a as usize).mObjectKind.mValue
                    >= ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT
                {
                    ee_sim::units::cu_body::game::ee_units_cu_body(
                        ee_sim::units::cu_life::EE_UNITS_CU_DO_GET_CHECKSUM,
                        core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                        3,
                        0,
                        0,
                    ) as i32 as u32 as i64
                } else {
                    0
                }
            }
            EE_AI_NEXT_HOST_SIM_SEED => crate::gamecpp::records::physics_obj(physics()).random[0] as i64,
            EE_AI_NEXT_HOST_SIM_INPUTS => {
                crate::gamecpp::records::physics_obj(physics()).members.mInputMessagesProcessed as i64
            }
            _ => 0,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The per-unit interface's host (ee_sim::ai units_bind.rs `EE_AI_UNITS_HOST_*`; was EECPNextUnits.cpp's
// `ee_ai_units_host_cpp`): the records' answers are ee_sim's (units_native.rs); here the world's units by id, a
// command run as the human's message, the borrowed slot, the manifest's flags, a tech node's scaled cost, the purchase
// test, the stance, the gate fit, the resources and the tribute.

use ee_sim::ai::units_bind::case_ops::{EE_AI_UNITS_HOST_EXEC_RUN, EE_AI_UNITS_HOST_SLOT_IS_ME};
use ee_sim::ai::units_bind::host_ops::EE_AI_UNITS_HOST_GATE_FITS;
use ee_sim::ai::units_bind::more::{
    EE_AI_UNITS_HOST_CAN_BUY, EE_AI_UNITS_HOST_FILLS_GARRISON, EE_AI_UNITS_HOST_NODE_COST, EE_AI_UNITS_HOST_STANCE,
};
use ee_sim::ai::units_bind::world_ops::{
    EE_AI_UNITS_HOST_ADD_RESOURCE, EE_AI_UNITS_HOST_ADD_TRIBUTE, EE_AI_UNITS_HOST_TAKE_RESOURCE,
};
use ee_sim::ai::units_bind::{EeAiUnitsMessage, EE_AI_UNITS_HOST_SEES_ALL, EE_AI_UNITS_HOST_UNIT};

/// A command's message as the human's (`EECPUnitsExec`): the record of type `kind` with the values (an integer, a
/// float, a point; the C++ built the counts 0..5 and 7 only), run from slot `slot` (0: as it is), then freed.
fn exec(kind: u8, m: &EeAiUnitsMessage, slot: u8) {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue};
    if !matches!(m.count, 0..=5 | 7) {
        return;
    }
    let values: Vec<EeGamecppMrValue> = m.values[..m.count as usize]
        .iter()
        .map(|v| match v.kind {
            2 => EeGamecppMrValue { floats: [v.x, v.y, 0.0], is_float: true, ..EeGamecppMrValue::integer(0) },
            1 => EeGamecppMrValue::float(v.x),
            _ => EeGamecppMrValue::integer(v.i),
        })
        .collect();
    let message = new_record(kind, &values);
    if slot != 0 {
        crate::physics::set_originating_slot(message, slot);
    }
    crate::lle::nemsg::execute(message as usize);
    crate::lle::nemsg::release(message as usize);
}

/// The host of the per-unit interface: one operation of units_bind.rs's `EE_AI_UNITS_HOST_*` (0 for an unknown one).
///
/// # Safety
/// The operation's objects are live; `out` is its record (or null).
pub unsafe fn ee_ai_units_host_cpp(op: i32, me: *mut c_void, a: i64, b: i64, c: i64, out: *mut c_void) -> i64 {
    // SAFETY (every arm): the bindings hand live objects of the operation, on the simulation thread
    unsafe {
        if let Some(r) = ee_sim::ai::units_bind::native::op(op, me, a, b, c, out) {
            return r;
        }
        let world = crate::gamecpp::records::g_world() as *mut c_void;
        match op {
            EE_AI_UNITS_HOST_UNIT => {
                if a > 0 {
                    crate::rts::world::g_world_unit(a as u32) as i64
                } else {
                    0
                }
            }
            EE_AI_UNITS_HOST_EXEC_RUN => {
                exec(a as u8, &*(out as *const EeAiUnitsMessage), b as u8);
                0
            }
            EE_AI_UNITS_HOST_SLOT_IS_ME => {
                i64::from(crate::gamecpp::world::ee_gamecpp_world_player_by_slot(world, a as u8) == me)
            }
            EE_AI_UNITS_HOST_SEES_ALL => i64::from(ee_cp_engine_sees_all(me)),
            EE_AI_UNITS_HOST_FILLS_GARRISON => i64::from(ee_cp_engine_fills_garrison(me)),
            EE_AI_UNITS_HOST_NODE_COST => {
                let cost = crate::tech_tree::objects::ee_gamecpp_tech_obj_cost(
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    b as i32,
                    c as i32,
                    1.0,
                );
                (*crate::gamecpp::records::cp_fields(me as usize)).scale_cost(cost) as i64
            }
            EE_AI_UNITS_HOST_CAN_BUY => i64::from(
                crate::gamecpp::msg_direct::player_econ(
                    me as usize,
                    ee_sim::units::player_econ::EE_UNITS_ECON_CAN_BUY,
                    0,
                    a as i32 as i64,
                    b as i32 as i64,
                    0,
                    0.0,
                    0,
                ) != 0,
            ),
            EE_AI_UNITS_HOST_STANCE => {
                let id = (*ee_sim::world::player_fields::rts_of(me as u64)).mPlayerID;
                crate::gamecpp::world::ee_gamecpp_world_set_stance(world, id, a as i32, b as i32);
                0
            }
            // EEDoesWallGateFitOnUnit(a, b, c, units): the units into a fresh vector (the host's scratch vector, read by no one)
            EE_AI_UNITS_HOST_GATE_FITS => {
                let (x, y) = {
                    let t = ee_sim::world::WorldRead::begin();
                    ee_sim::world::UnitView::of(&t, a as u64).map_or((0, 0), |u| u.tile_xy())
                };
                let units = ee_sim::units::ucb_gate::game::ai_gate_units();
                let fits = ee_sim::units::ucn_noted::ee_units_ucn_wall_gate_fit(
                    x as i32,
                    y as i32,
                    b as i32 as i32,
                    c as i32 as u32,
                    units as u64,
                );
                i64::from(fits)
            }
            EE_AI_UNITS_HOST_TAKE_RESOURCE => {
                ee_sim::units::player_kind::ee_units_player_take_resource(
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    b as i32,
                    c as i32,
                );
                0
            }
            EE_AI_UNITS_HOST_ADD_RESOURCE => {
                ee_sim::units::player_kind::ee_units_player_add_resource(
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    b as i32,
                    c as i32,
                );
                0
            }
            EE_AI_UNITS_HOST_ADD_TRIBUTE => {
                crate::gamecpp::msg_direct::add_tribute(a as usize, (b >> 32) as i32, b as i32 as i32, c as i32);
                0
            }
            _ => 0,
        }
    }
}

/// `EECPUnitsOnAttackPlayer`: the order to attack (or defend) a player, as the computer player's per-unit event.
pub fn units_on_attack_player(cp: *mut c_void, player: i32, defend: bool) {
    ee_sim::ai::units_bind::units_on_player(
        ee_sim::ai::CpHandle::from_ptr(cp),
        if defend { 9 } else { 8 },
        player,
        0,
        0,
    );
}
