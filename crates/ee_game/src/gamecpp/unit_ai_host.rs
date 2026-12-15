//! `EEUnitAI.cpp` hosts answered directly in Rust (sim round 3): unit AI script file I/O,
//! and goal host (`GoalOp`).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use core::ffi::CStr;

use ee_base::fs::path_obj::FoundFile;
use ee_base::ustring::EeUWideStringObj;

use ee_sim::units::rust_goal::{run_goal, EeUnitsGoalContext, EeUnitsGoalHost, EeUnitsGoalIo, GoalService};
use ee_sim::units::script::{read_script, ScriptFile, ScriptSource};

use crate::gamecpp::records::{self as rec};
use crate::gamecpp::{wstr, P};

/// `IDS_HAS_STARTED_CONSTRUCTING_WONDER` (ee/EEStringIDs.h).
const IDS_HAS_STARTED_CONSTRUCTING_WONDER: i64 = 30478;
/// `kFileAccessRead` (lle/FSFile.h).
const FILE_ACCESS_READ: u32 = 1;
/// `keeucwTotal` (ee/EEUnitClassKinds.h).
#[allow(dead_code)]
const WEAPON_TOTAL: i32 = 6;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_targetable;
}

#[derive(Default)]
pub(super) struct UnitScript(Option<FoundFile>);
impl ScriptFile for UnitScript {
    fn find(&mut self, name: &[u8]) -> bool {
        self.0 = super::startup::with_data_path(|path| path.find_owned(name).ok()).flatten();
        self.0.is_some()
    }
    fn open(&mut self) -> bool {
        self.0.as_mut().is_some_and(|f| f.file_mut().open(FILE_ACCESS_READ) == 0)
    }
    fn length(&self) -> u32 {
        let mut len = 0;
        if let Some(f) = &self.0 {
            f.file().length(&mut len);
        }
        len
    }
    fn read_bytes(&mut self, bytes: &mut [u8]) {
        if let Some(f) = &mut self.0 {
            f.file_mut().read_bytes(bytes);
        }
    }
    fn close(&mut self) {
        self.0 = None;
    }
}

impl ScriptSource for UnitScript {
    fn departure(&self) -> ee_sim::units::script::AircraftDeparture {
        ee_sim::units::script::AircraftDeparture {
            distance: 1000.0,
            flight_time_ms: 1_000_000,
            transfer_to_neutral: |unit| ee_sim::units::uu_body::game::convert(unit, 0, false, apply_unit_action),
        }
    }

    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        read_script(self, name)
    }
}

/// `WonderStartedChat`: notice of another player's wonder in the chat log.
fn wonder_started_chat(unit: usize, target: usize) {
    use crate::screens::editor_selt::{c_format, EeScreensSeltArg as Arg};
    let mut fmt = EeUWideStringObj::new();
    let mut name = EeUWideStringObj::new();
    wstr::resource(&mut fmt as *mut _ as P, IDS_HAS_STARTED_CONSTRUCTING_WONDER);
    let target_class = rec::unit_class(target);
    wstr::resource(&mut name as *mut _ as P, rec::uc(target_class).mNameStringID as i64);
    let pl = rec::unit_player(unit);
    let pl_name = rec::ref_of(ee_sim::units::player_objects::names_of(pl as u64)).mName.bytes_vec();
    let out = c_format(fmt.bytes(), &[Arg::Text(&pl_name), Arg::Text(name.bytes())]);
    wstr::add_chat_text(&out);
    wstr::free_wide(&mut fmt);
    wstr::free_wide(&mut name);
}

/// Game-owned services used while executing unit and combat goals.
pub fn goal_host_op(request: GoalService<'_>) -> i64 {
    match request {
        GoalService::AppendText { buffer, text } => {
            wstr::append(buffer, text.as_bytes());
            0
        }
        GoalService::AppendClassName { buffer, unit: a } => {
            if let Some(name) = rec::try_with_unit_class(a as usize, |class| class.name_str().to_owned()) {
                wstr::append(buffer, name.as_bytes());
            }
            0
        }
        GoalService::ReplaceUnit { unit: a, class: b } => {
            use ee_sim::units::uu_body::{game::replace_for_player, Replacement};
            // Staged players may have no world slot yet. Resolve the same
            // player handle as the old unit before replacement mutates it.
            let player = rec::read_unit(rec::UnitKey::Handle(a as P), |world, unit| {
                let owner = world.player_handle(unit.rts.mPlayer?);
                Some(world.player_by_handle(owner)?.rts.mPlayerID as i64)
            })
            .unwrap_or(0);
            replace_for_player(Replacement { unit: a, player, class: b }, apply_unit_action);
            0
        }
        // The worker's FinishBuilding transaction may submit a local replant
        // before loading buttons or advancing to the next building part.
        GoalService::FinishBuilding { building: a } => {
            ee_sim::units::cu_body::game::set_built_with_input(a, true, true, true, replant);
            0
        }
        GoalService::RefreshGroup => {
            if crate::screens::ui_objects::main_game_form() as usize != 0 {
                crate::gamecpp::records::with_main_form(|r| r.mRefreshGroup = true);
            }

            0
        }
        GoalService::WonderChat { unit: a, building: b } => {
            wonder_started_chat(a as usize, b as usize);
            0
        }
        GoalService::VerifyTarget { attacker: a, target } => {
            #[cfg(test)]
            let _ = (a, target);
            #[cfg(not(test))]
            {
                let class = rec::unit_class(target as usize) as u64;
                if sys::ee_units_uu_targetable(a, class, 0) == 0 {
                    ee_base::error::verify(
                        "EEUnitAI.cpp",
                        729,
                        "ee_units_uu_targetable(inA, target->GetClass(), 0) != 0",
                    );
                }
                let w = rec::uc(class as P).mWeapon;
                if !(0..WEAPON_TOTAL).contains(&w) {
                    ee_base::error::verify("EEUnitAI.cpp", 730, "weapon >= 0 && weapon < keeucwTotal");
                }
            }
            0
        }
    }
}

fn run_goal_cmd(cmd: ee_sim::units::rust_goal::GoalAction, goal: u64, ctx: EeUnitsGoalContext) -> String {
    let host = EeUnitsGoalHost { context: ctx, op: goal_host_op };
    let mut io = EeUnitsGoalIo::default();
    let k = ee_sim::units::goal_obj::goal_kind_at(goal as usize);
    run_goal((cmd, k), goal, (0, 0), &mut io, &host);
    host.context.dump.into_inner()
}

pub(crate) fn goal_dump(goal: usize) -> String {
    if goal == 0 {
        return String::new();
    }
    run_goal_cmd(ee_sim::units::rust_goal::GoalAction::Dump, goal as u64, EeUnitsGoalContext::default())
}

/// Unused `CStr` import guard helper for clippy.
#[allow(dead_code)]
fn _cstr_marker(_: &CStr) {}

// ---- EEFOFindNewTargetNearOldTarget.cpp hosts

// ---- EEComplexUnit.cpp hosts

/// Execute immediately: conversion must grant the upgrade before copying the unit,
/// and replanting posts to the local input stream in simulation order.
pub fn apply_unit_action(action: ee_sim::units::uu_body::UnitAction) {
    use ee_sim::units::player_objects::with_player_civ_mut;
    use ee_sim::units::uu_body::UnitAction;
    match action {
        UnitAction::Grant { player, upgrade } => {
            let (_, cost) = crate::civilization::price(player, upgrade);
            with_player_civ_mut(player, |_, civ| {
                civ.mMaxPoints = civ.mMaxPoints.wrapping_add(cost);
                civ.mAvailablePoints = civ.mMaxPoints;
            });
            crate::civilization::buy_for_player(player, upgrade);
        }
        UnitAction::Replant { unit_id } => replant(unit_id),
    }
}

pub(crate) fn replant(unit_id: u32) {
    crate::sim_world::shared().farms.replant(unit_id);
}
