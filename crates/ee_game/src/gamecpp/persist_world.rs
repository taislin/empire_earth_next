//! The saved world's chunk (was EEPWorldHelper.cpp, 0x14bd64..0x14c6b1): the helper's constructors, `Load`, `Save`
//! and `Restore`, the teams' load and save, and the host of ee_sim's world_save.rs (the running state from save
//! 0.254 on: the unit chain, the stepped units, the forests, the computer players' schedule, the tiles', regions' and
//! players' units, the ghosts the goals hold, the other systems' parts), with its two parts of this file (the tech
//! nodes not allowed, 0.282; the tiles' terrain types, 0.283) and the loaded ghosts' making.
//!
//! The helper's plain members from `mTimeOfDay` to `mUsingCarbon` are read in place ([`EePWorldHelperFields`]).

#![allow(non_snake_case)]
// the C++'s `inMajorVersion <= 0` on unsigned versions, kept as written
#![allow(clippy::unnecessary_cast, clippy::missing_safety_doc, clippy::absurd_extreme_comparisons)]

use crate::gamecpp::pobj;
use std::ffi::c_void;

use ee_base::fs::CppFile;
use ee_sim::ai::next_game::schedule;
use ee_sim::app::active::StepList;
use ee_sim::app::active_ffi;
use ee_sim::astar::cm_file;
use ee_sim::astar::cm_io;
use ee_sim::astar::pm::{load_part, save_part, SavedPart};
use ee_sim::combat::regions::{regions_order_in, regions_restore_in};
use ee_sim::cp::player_game::{apply_loaded_zones, experiment_timers, resource_state, LoadedCpBlock};
use ee_sim::save_versions::*;
use ee_sim::units::group_host::{ee_units_groups_load_active, ee_units_groups_save_active};
use ee_sim::units::world_save::*;
#[cfg(test)]
use ee_sim::world::game_hooks::SharedWorld;
use ee_sim::world::game_hooks::{LoadPhase, LoadQueue};
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

use super::persistent::{Pf, PF_BEYOND_END, PF_OK};
use super::P;

/// `EEPWorldHelper`'s members from `mTimeOfDay` (+0x1c) to `mUsingCarbon` (+0x3b), in the class's order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EePWorldHelperFields {
    pub mTimeOfDay: f32,
    pub mZoom: f32,
    pub mGameSpeed: f32,
    pub mPopulationLimit: u32,
    pub mNumberOfWondersToWin: u32,
    pub mTownIDCounter: i32,
    pub mHerdIDCounter: u16,
    pub mC36: i8,
    pub mVictoryEnabled: bool,
    pub mUnitImprovementsAllowed: bool,
    pub mTeamsLocked: bool,
    pub mCheatsEnabled: bool,
    pub mUsingCarbon: bool,
}

/// The save chunk retains its source through serialization of every live block.
#[derive(Clone)]
pub(super) struct SaveWorld {
    pub owner: &'static crate::sim_world::WorldCell,
    pub areas: std::sync::Arc<ee_sim::tech::area_records::AreaRecords>,
}

/// The host's context: the file and its version (null at the first tick's restore).
#[derive(Default)]
struct PwCtx<'a> {
    owner: Option<&'static crate::sim_world::WorldCell>,
    fixups: Option<&'a LoadQueue>,
    areas: Option<std::sync::Arc<ee_sim::tech::area_records::AreaRecords>>,
    file: P,
    major: u32,
    minor: u32,
}

impl<'a> PwCtx<'a> {
    fn loading(file: P, major: u32, minor: u32, destination: super::persistent::LoadDestination<'a>) -> Self {
        Self {
            file,
            major,
            minor,
            areas: Some(destination.session.areas.clone()),
            owner: Some(destination.owner),
            fixups: Some(&destination.session.fixups),
        }
    }

    fn saving(file: P, major: u32, minor: u32, source: SaveWorld) -> Self {
        Self { file, major, minor, areas: Some(source.areas), owner: Some(source.owner), fixups: None }
    }

    fn owner(&self) -> &'static crate::sim_world::WorldCell {
        self.owner.expect("a live world block needs its source or destination")
    }

    fn fixups(&self) -> &LoadQueue {
        self.fixups.expect("only a load may defer world restoration")
    }
}

/// `EEPWorldHelper::mScenarioManager` (after the tag; EESaveLoad.cpp's static_assert).
fn scenario_of<'a>(helper: P) -> &'a mut P {
    super::records::at_head_mut(helper, core::mem::size_of::<P>())
}

/// `&EEPWorldHelper::mTimeOfDay`: the plain members after the tag and the scenario manager (EESaveLoad.cpp's
/// static_assert).
fn fields(helper: P) -> *mut EePWorldHelperFields {
    (helper + 2 * std::mem::size_of::<P>()) as *mut EePWorldHelperFields
}

fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's RTSUnit record, used before the next C++ call that changes it
    crate::gamecpp::records::un_rts_mut(u)
}

fn unf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    crate::gamecpp::records::un(u)
}

fn cxf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    crate::gamecpp::records::cx(cx)
}

fn num_players() -> u32 {
    super::message::num_players()
}

/// `gWorld.mMap` (0: none).
fn map() -> P {
    super::map::world_map()
}

fn player(i: u64) -> P {
    crate::gamecpp::records::g_player(i as usize)
}

fn unit_id(u: P) -> u32 {
    rts(u).mUnitID
}

fn world_unit(id: u32) -> P {
    crate::gamecpp::gameops_direct::world_unit(0, &[id as i64], &[]) as usize
}

/// `EEPWorldHelper()`: no teams, improvements, team lock and cheats allowed.
pub(super) fn ee_gamecpp_pwh_init(helper: *mut c_void) {
    let helper = helper as P;
    *scenario_of(helper) = 0;
    super::teams::helper_new(helper);
    *super::records::at_head_mut::<EePWorldHelperFields>(fields(helper) as P, 0) = EePWorldHelperFields {
        mUnitImprovementsAllowed: true,
        mTeamsLocked: true,
        mCheatsEnabled: true,
        ..Default::default()
    };
}

/// `EEPWorldHelper(EEWorld&)`: the world's teams, time of day, zoom, speed, limits, victory and cheat settings and id
/// counters.
pub(super) fn ee_gamecpp_pwh_from_world(
    owner: &crate::sim_world::WorldCell,
    helper: *mut c_void,
    world: *mut c_void,
    camera: &ee_sim::world::camera_targets::CameraTargets,
) {
    let (helper, w) = (helper as P, world as P);
    *scenario_of(helper) = 0;
    let f = super::records::at_head_mut::<EePWorldHelperFields>(fields(helper) as P, 0);
    f.mTimeOfDay = crate::gamecpp::records::world(w).mTimeOfDay;
    f.mZoom = camera.zoom();
    f.mGameSpeed = crate::gamecpp::records::world_rts(w).mGameSpeed;
    f.mPopulationLimit = crate::gamecpp::records::world_rts(w).mPopulationLimit as u32;
    f.mNumberOfWondersToWin = crate::gamecpp::records::world(w).mNumberOfWondersToWin;
    f.mC36 = 0;
    let ids = super::teams::helper_from_world(owner, helper);
    let f = super::records::at_head_mut::<EePWorldHelperFields>(fields(helper) as P, 0);
    f.mVictoryEnabled = crate::gamecpp::records::world(w).mVictoryEnabled;
    f.mUnitImprovementsAllowed = crate::gamecpp::records::world(w).mUnitImprovementsAllowed;
    f.mTeamsLocked = crate::gamecpp::records::world(w).mTeamsLocked;
    f.mCheatsEnabled = crate::gamecpp::records::world(w).mCheatsEnabled;
    f.mTownIDCounter = ids.town;
    f.mHerdIDCounter = ids.herd;
    f.mUsingCarbon = crate::gamecpp::records::world(w).mUsingCarbon;
}

/// `EEPWorldHelper::Load`: the teams, world settings and id counters (the Carbon flag from 0.239 on), the running
/// state (from 0.254: world_save.rs), then the chat log and the main game form; only the form's error.
pub(super) fn ee_gamecpp_pwh_load(
    helper: *mut c_void,
    major: u32,
    minor: u32,
    file: *mut c_void,
    destination: super::persistent::LoadDestination<'_>,
) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    super::teams::helper_load(helper, major, minor, file);
    let f = super::records::at_head_mut::<EePWorldHelperFields>(fields(helper) as P, 0);
    file.read_ulong(&mut f.mNumberOfWondersToWin);
    file.read_f32(&mut f.mTimeOfDay);
    file.read_i8(&mut f.mC36);
    file.read_f32(&mut f.mZoom);
    file.read_ulong(&mut f.mPopulationLimit);
    file.read_f32(&mut f.mGameSpeed);
    file.read_bool(&mut f.mVictoryEnabled);
    file.read_bool(&mut f.mUnitImprovementsAllowed);
    file.read_bool(&mut f.mTeamsLocked);
    file.read_bool(&mut f.mCheatsEnabled);
    file.read_long(&mut f.mTownIDCounter);
    file.read_u16(&mut f.mHerdIDCounter);
    if major <= 0 && minor < 0xef {
        f.mUsingCarbon = false;
    } else {
        file.read_bool(&mut f.mUsingCarbon);
    }
    if EESaveHasLiveState(major, minor) {
        let mut ctx = PwCtx::loading(file.0, major, minor, destination);
        load_live(&mut ctx);
    }
    chat_log_io(file, false);
    main_form_io(file, major, minor, false)
}

#[cfg(not(test))]
fn chat_log_io(file: Pf, save: bool) {
    crate::screens::chat_log_ffi::chat_log_io(file, save);
}

#[cfg(test)]
fn chat_log_io(_file: Pf, _save: bool) {}

/// `gUIManager->GetMainGameForm()->Load` / `Save`: its two blinking flags (screens hud_more_ffi.rs).
fn main_form_io(file: Pf, major: u32, minor: u32, save: bool) -> i32 {
    #[cfg(not(test))]
    {
        let (mut info, mut button) =
            crate::gamecpp::records::with_main_form(|f| (f.mInfoBlinking, f.mIsButtonBlinking))
                .expect("the main game form");
        if save {
            crate::screens::hud_more_ffi::ee_screens_mff_save(info, button, file.0) as i32
        } else {
            let result = crate::screens::hud_more_ffi::ee_screens_mff_load(
                &mut info,
                &mut button,
                major as u32,
                minor as u32,
                file.0,
            );
            crate::gamecpp::records::with_main_form(|f| (f.mInfoBlinking, f.mIsButtonBlinking) = (info, button));
            result as i32
        }
    }
    #[cfg(test)]
    {
        let _ = (file, major, minor, save);
        0
    }
}

/// `EEPWorldHelper::Save`: as Load's order (the Carbon flag always), the running state, the chat log and the main game
/// form; only the form's error.
pub(super) fn ee_gamecpp_pwh_save(
    helper: *mut c_void,
    major: u32,
    minor: u32,
    file: *mut c_void,
    source: Option<SaveWorld>,
) -> i32 {
    let (helper, file) = (helper as P, Pf(file as P));
    super::teams::helper_save(helper, file);
    let f = *super::records::at_head_mut::<EePWorldHelperFields>(fields(helper) as P, 0);
    file.write_ulong(f.mNumberOfWondersToWin);
    file.write_f32(f.mTimeOfDay);
    file.write_i8(f.mC36);
    file.write_f32(f.mZoom);
    file.write_ulong(f.mPopulationLimit);
    file.write_f32(f.mGameSpeed);
    file.write_bool(f.mVictoryEnabled);
    file.write_bool(f.mUnitImprovementsAllowed);
    file.write_bool(f.mTeamsLocked);
    file.write_bool(f.mCheatsEnabled);
    file.write_long(f.mTownIDCounter);
    file.write_u16(f.mHerdIDCounter);
    file.write_bool(f.mUsingCarbon);
    if EESaveHasLiveState(major, minor) {
        let Some(source) = source else {
            return super::persistent::PF_FAILED as i32;
        };
        let mut ctx = PwCtx::saving(file.0, major, minor, source);
        save_live(&mut ctx);
    }
    chat_log_io(file, true);
    main_form_io(file, major, minor, true)
}

/// `EEPWorldHelper::Restore`: the loaded teams, world settings and id counters into the game state (and its scenario
/// manager, if any).
pub fn ee_gamecpp_pwh_restore(helper: *mut c_void, state: *mut c_void) {
    let (helper, st) = (helper as P, state as P);
    let scenario = *scenario_of(helper);
    if scenario != 0 {
        super::persist_save::set_scenario(st, scenario);
    }
    super::teams::helper_to_state(helper);
    let f = *super::records::at_head_mut::<EePWorldHelperFields>(fields(helper) as P, 0);
    let t = crate::gamecpp::records::state_mut(st);
    let o = crate::gamecpp::records::at_head_mut::<ee_sim::app::options_fields::EeAppOptionsFields>(
        crate::gamecpp::records::state_options_ptr(st),
        0,
    );
    o.mWondersForVictory = f.mNumberOfWondersToWin;
    t.mTimeOfDay = f.mTimeOfDay;
    t.mC4FA = f.mC36;
    t.mZoom = f.mZoom;
    o.mUnitLimit = f.mPopulationLimit;
    t.mGameSpeed = f.mGameSpeed;
    o.mVictory = f.mVictoryEnabled;
    t.mUnitImprovementsAllowed = f.mUnitImprovementsAllowed;
    o.mCheatCodes = f.mCheatsEnabled;
    t.mTeamsLocked = f.mTeamsLocked;
    t.mTownIDCounter = f.mTownIDCounter;
    t.mHerdIDCounter = f.mHerdIDCounter as i16;
    t.mUsingCarbon = f.mUsingCarbon;
}

fn predicate(feature: SaveFeature) -> fn(u32, u32) -> bool {
    match feature {
        SaveFeature::RunningState => EESaveHasRunningState,
        SaveFeature::RegionOrder => EESaveHasRegionOrder,
        SaveFeature::ExperimentTimers => EESaveHasExperimentTimers,
        SaveFeature::Towns => EESaveHasTowns,
        SaveFeature::TownAreas => EESaveHasTownAreas,
        SaveFeature::Ghosts => EESaveHasGhosts,
        SaveFeature::GhostResources => EESaveHasGhostResources,
        SaveFeature::GoalGhosts => EESaveHasGoalGhosts,
        SaveFeature::ContinentRegions => EESaveHasContinentRegions,
        SaveFeature::ResourceState => EESaveHasResourceState,
        SaveFeature::PlayerUnitOrder => EESaveHasPlayerUnitOrder,
        SaveFeature::PathSearches => EESaveHasPathSearches,
        SaveFeature::ActiveGroups => EESaveHasActiveGroups,
        SaveFeature::GraphSearches => EESaveHasGraphSearches,
        SaveFeature::TechAllowed => EESaveHasTechAllowed,
        SaveFeature::TileTypes => EESaveHasTileTypes,
    }
}

/// The area effects' part (`EEAELoadRunningState` / `EEAESaveRunningState`: screens civ_whole_ffi.rs); None for
/// another part. A save's result is 0.
fn area_effects_part(ctx: &PwCtx<'_>, file: *mut c_void, load: bool, which: WorldPart) -> Option<i64> {
    if which != WorldPart::AreaEffects {
        return None;
    }
    #[cfg(not(test))]
    {
        if load {
            return Some(crate::screens::civ_whole_ffi::ee_screens_aes_load(
                ctx.owner(),
                ctx.areas.clone().expect("loaded world owner"),
                file,
                ctx.fixups(),
            ) as i64);
        }
        let areas = ctx.areas.as_ref().expect("live save owner");
        crate::screens::civ_whole_ffi::ee_screens_aes_save(ctx.owner(), areas, file);
    }
    #[cfg(test)]
    let _ = (ctx.areas.as_ref(), file, load);
    Some(0)
}

/// Blocks staged in the destination world while restoring a running game.
/// Ghosts and regions are decoded before acquiring the destination. Timers
/// and claims use the live computer-player state for their stream format.
enum WorldBlock {
    Ghosts(Vec<EeUnitsWorldGhost>),
    Regions(Vec<u8>),
    Timers { file: u64, load: bool },
    Resources { file: u64, load: bool },
}
impl WorldBlock {
    fn transfer(self, ctx: &PwCtx<'_>) -> i32 {
        let (status, loaded) = ctx.owner().update(std::panic::Location::caller(), |world| {
            match self {
                Self::Ghosts(records) => install_ghost_records(world, records),
                Self::Regions(bytes) => cm_file::stage_regions(world, bytes),
                Self::Timers { file, load } => return experiment_timers(world, file, load),
                Self::Resources { file, load } => return resource_state(world, file, load),
            }
            (0, None)
        });
        if let Some(block) = loaded {
            ctx.fixups().after_load_world(Box::new(move |w| match block {
                LoadedCpBlock::Timers => w.cp_timers.apply_loaded_timers(),
                LoadedCpBlock::Claims(zones) => {
                    w.cp_timers.apply_loaded_claims();
                    apply_loaded_zones(w, zones);
                }
            }));
        }
        status
    }
}

/// The parts whose load and save are Rust's: the path manager's three (`EEPathManager::LoadRunningState` ..
/// `SaveGraphSearches`), the computer players' two state blocks (`EECPLoad/SaveExperimentTimers`,
/// `EECPLoad/SaveResourceState`), the continent regions (`EELoad/SaveContinentRegions`) and the active groups
/// (`EELoad/SaveActiveGroups`); a save's result is 0, as the C++ calls' was dropped. None for the other parts.
fn rust_part(ctx: &PwCtx<'_>, file: *mut c_void, load: bool, which: WorldPart) -> Option<i64> {
    let path = |part: SavedPart| {
        if load {
            i64::from(load_part(part, CppFile(file), ctx.fixups()).err().unwrap_or(0))
        } else {
            save_part(part, CppFile(file));
            0
        }
    };
    // SAFETY (the calls below): the saved game's file, its primitives and the game's continent record
    Some(match which {
        WorldPart::PathRunning => path(SavedPart::Running),
        WorldPart::PathSearches => path(SavedPart::Searches),
        WorldPart::GraphSearches => path(SavedPart::GraphSearches),
        WorldPart::ContinentRegions if !load => {
            let bytes = ctx.owner().inspect(std::panic::Location::caller(), cm_file::encode_regions);
            cm_file::save(&mut CppFile(file), &bytes);
            0
        }
        WorldPart::ContinentRegions => {
            // A short read still replaces the old block with an empty one.
            let (status, bytes) = cm_file::load(&mut CppFile(file));
            WorldBlock::Regions(bytes).transfer(ctx);
            i64::from(status)
        }
        WorldPart::ExperimentTimers | WorldPart::ResourceState => {
            let block = if which == WorldPart::ExperimentTimers {
                WorldBlock::Timers { file: file as u64, load }
            } else {
                WorldBlock::Resources { file: file as u64, load }
            };
            let status = block.transfer(ctx);
            if load {
                i64::from(status)
            } else {
                0
            }
        }
        WorldPart::ActiveGroups if load => ({ ee_units_groups_load_active(file, ctx.fixups()) }) as i64,
        WorldPart::ActiveGroups => {
            ee_units_groups_save_active(file);
            0
        }
        _ => return None,
    })
}

fn part(ctx: &PwCtx<'_>, load: bool, which: WorldPart, town_areas: bool) -> i64 {
    #[cfg(test)]
    let _ = town_areas;
    let file = Pf(ctx.file);
    match which {
        WorldPart::TechAllowed => {
            if load {
                return load_tech_allowed(file, ctx.fixups());
            }
            save_tech_allowed(file);
            0
        }
        WorldPart::TileTypes => {
            if load {
                return load_tile_types(file, ctx.fixups());
            }
            save_tile_types(file);
            0
        }
        // `EELoadTowns` (the pending towns dropped at the loaded game's first tick) / `EESaveTowns` (ee_sim town_save.rs)
        #[cfg(not(test))]
        WorldPart::Towns if load => {
            let (r, pending) = ee_sim::units::town_save::load_file(ctx.owner(), file.0, town_areas);
            if let Some(towns) = pending {
                ctx.owner().update(std::panic::Location::caller(), |world| towns.install(world));
            }
            r as i64
        }
        #[cfg(not(test))]
        WorldPart::Towns => {
            ee_sim::units::town_save::save_file(ctx.owner(), file.0);
            0
        }
        _ => rust_part(ctx, file.0 as *mut c_void, load, which)
            .or_else(|| area_effects_part(ctx, file.0 as *mut c_void, load, which))
            .unwrap_or(0),
    }
}

impl ee_sim::units::save_prim::SaveIo for PwCtx<'_> {
    fn transfer(&mut self, field: ee_sim::units::save_prim::Primitive<'_>) -> i32 {
        ee_sim::units::player_save::SaveCtx(self.file).transfer(field)
    }
}
impl WorldHost for PwCtx<'_> {
    fn has(&self, feature: SaveFeature) -> bool {
        predicate(feature)(self.major, self.minor)
    }
    fn load_part(&mut self, section: WorldPart, town_areas: bool) -> i32 {
        part(self, true, section, town_areas) as i32
    }
    fn save_part(&mut self, section: WorldPart) {
        part(self, false, section, false);
    }
    fn after_load(&mut self, pending: Pending) {
        // Only the owned record survives until the first tick. The file has closed.
        let owner = self.owner();
        self.fixups().after_load(
            LoadPhase::Restore,
            Box::new(move || restore(&mut PwCtx { owner: Some(owner), ..Default::default() }, &pending)),
        );
    }
    fn debug(&mut self, text: &str) {
        ee_base::error::debug_out(text.as_bytes());
    }
    fn unit_id(&self, unit: u64) -> u32 {
        unit_id(unit as P)
    }
    fn chain(&self) -> Vec<u64> {
        self.owner()
            .inspect(std::panic::Location::caller(), |world| {
                let first = world.units().first_placed()?;
                let mut chain = vec![first.as_handle()];
                let mut next = first.tile_node.map_or(0, |link| link.next);
                while next != 0 {
                    chain.push(next as u64);
                    next = world
                        .units()
                        .get_by_handle(next as u64)
                        .and_then(|unit| unit.tile_node)
                        .map_or(0, |link| link.next);
                }
                Some(chain)
            })
            .unwrap_or_default()
    }
    fn unit(&self, id: u32) -> u64 {
        world_unit(id) as u64
    }
    fn in_chain(&self, unit: u64) -> bool {
        let u = unit as P;
        self.owner()
            .inspect(std::panic::Location::caller(), |world| {
                let unit = world.units().get_by_handle(u as u64)?;
                Some(
                    unit.tile_node?.prev != 0
                        || world.units().first_placed().is_some_and(|head| head.as_handle() == u as u64),
                )
            })
            .unwrap_or(false)
    }
    fn tile_x(&self, unit: u64) -> i32 {
        rts(unit as P).mTileX as i32
    }
    fn link(&mut self, unit: u64, previous: u64) {
        let to = if previous != 0 { previous as P } else { ee_sim::units::placement::HEAD };
        self.owner().update(std::panic::Location::caller(), |w| ee_sim::units::placement::link_in(w, unit, to));
    }
    fn complex(&self, id: u32) -> u64 {
        let u = world_unit(id);
        if u != 0 && rts(u).mObjectKind.mValue == ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            u as u64
        } else {
            0
        }
    }
    fn step_list(&self, list: StepList) -> Vec<u64> {
        self.owner().inspect(std::panic::Location::caller(), |world| active_ffi::active_handles_in(world, list))
    }
    fn set_step_list(&mut self, list: StepList, units: &[u64]) {
        self.owner().update(std::panic::Location::caller(), |world| {
            let ids: Vec<_> = units
                .iter()
                .map(|&u| if u == 0 { 0 } else { world.units().get_by_handle(u).expect("saved step unit").rts.mUnitID })
                .collect();
            active_ffi::active_set_list_in(world, list, &ids);
        });
    }
    // The stepped list holds a second reference. Pending changes hold just one.
    fn drop_step(&mut self, list: StepList, unit: u64) {
        let cx = unit as P;
        super::unit_dereference(cx);
        if list == StepList::Update {
            super::unit_dereference(cx);
            let id = unit_id(cx);
            self.owner().update(std::panic::Location::caller(), |world| active_ffi::set_active_in(world, id, false));
        }
    }
    fn add_step(&mut self, list: StepList, unit: u64) {
        let cx = unit as P;
        super::unit_reference(cx);
        if list == StepList::Update {
            super::unit_reference(cx);
            let id = unit_id(cx);
            self.owner().update(std::panic::Location::caller(), |world| active_ffi::set_active_in(world, id, true));
        }
    }
    fn timers(&self) -> SavedTimers {
        self.owner().inspect(std::panic::Location::caller(), cm_io::saved_timers)
    }
    fn forest_at(&self, x: i32, y: i32) -> u64 {
        ee_sim::astar::world_view::registered().area_at(ee_sim::astar::cm_queries::CmArea::Forest, x, y)
    }
    fn set_renewal(&mut self, forest: u64, time: u32) {
        cm_io::set_forest_next_renewal(forest, time);
    }
    fn forest_size(&self, forest: u64) -> usize {
        cm_io::area_tile_count(forest) as usize
    }
    fn after_load_ai_schedule(&mut self, saved: SavedSchedule) {
        schedule::queue_restore(saved, self.fixups());
    }
    fn tile_lists(&self, saved: Option<&[(u32, Vec<u32>)]>) -> TileLists {
        TileLists::capture(map() as u64, saved)
    }
    fn set_tile_lists(&mut self, changes: &[(u32, Vec<u64>)]) {
        TileLists::apply(map() as u64, changes);
    }
    fn region_order(&self) -> Vec<u32> {
        let m = map();
        let table = (m != 0).then(|| crate::rts::map::map(m)).and_then(|m| m.unit_regions_ref());
        self.owner().inspect(std::panic::Location::caller(), |world| regions_order_in(world, table))
    }
    fn restore_region(&mut self, index: u32, ids: &[u32]) -> i32 {
        let m = map();
        let mut cloned = (m != 0).then(|| crate::rts::map::map(m)).and_then(|m| m.unit_regions_ref()).cloned();
        let res = self
            .owner()
            .inspect(std::panic::Location::caller(), |world| regions_restore_in(world, cloned.as_mut(), index, ids));
        if res == 1 {
            if let Some(restored) = cloned {
                if let Some(live) = (m != 0).then(|| crate::rts::map::map_mut(m)).and_then(|m| m.unit_regions_mut()) {
                    *live = restored;
                }
            }
        }
        res
    }
    fn ghosts(&self) -> (Vec<u64>, usize) {
        let (dead, simple) = gather_ghosts();
        let complex = dead.len();
        (dead.into_iter().chain(simple).map(|u| u as u64).collect(), complex)
    }
    fn ghost_fields(&self, unit: u64, complex: bool) -> EeUnitsWorldGhost {
        let u = unit as P;
        let r = *rts(u);
        let class = super::records::unit_class(u);
        let pl = super::records::unit_player(u);
        let f = *unf(u);
        let mut ghost = EeUnitsWorldGhost {
            id: r.mUnitID as u32,
            unit_type: if class != 0 { super::records::uc(class).mUnitType as u32 } else { u32::MAX },
            player: if pl != 0 { super::records::pl_rts_mut(pl).mPlayerID as u32 } else { u32::MAX },
            hit_points: f.mHitPoints as i32,
            tile_x: r.mTileX as i32,
            tile_y: r.mTileY as i32,
            resource_type: f.mResourceType as u32,
            resource_amount: f.mResourceAmount as i32,
            is_complex: complex,
            ..Default::default()
        };
        if complex {
            ghost.is_built = cxf(u).mIsBuilt;
            ghost.placement = super::gameops_direct::cx_location(u).m;
        }
        ghost
    }
    fn install_ghosts(&mut self, records: Vec<EeUnitsWorldGhost>) {
        WorldBlock::Ghosts(records).transfer(self);
        crate::physics::after_load_ghosts(self.fixups());
    }
    fn player_count(&self) -> u32 {
        num_players()
    }
    fn player_unit_ids(&self, index: u32) -> Vec<u32> {
        ee_sim::units::player_roster::unit_ids(player(u64::from(index)) as u64)
    }
    fn restore_player_units(&mut self, index: u32, ids: &[u32]) -> bool {
        ee_sim::units::player_roster::restore_order(player(u64::from(index)) as u64, ids)
    }
}
fn add_held_ghost(u: P, complex: &mut Vec<P>, simple: &mut Vec<P>) {
    if u == 0 || world_unit(unit_id(u)) == u {
        return;
    }
    let cx = super::complex_cast(u); // (a removed unit's store fields read 0)
    if cx != 0 {
        if !complex.contains(&cx) {
            complex.push(cx);
        }
    } else if !simple.contains(&u) {
        simple.push(u);
    }
}

/// 0.262: the dead attackers the units hold, then (0.272, 0.275) the goals' resources, drop sites and attack targets
/// out of the world: the complex ones first, then the simple ones.
fn gather_ghosts() -> (Vec<P>, Vec<P>) {
    let mut dead: Vec<P> = Vec::new();
    let mut simple: Vec<P> = Vec::new();
    let players = num_players();
    for p in 0..players as u64 {
        let pl = player(p);
        let mut u = if pl != 0 { pobj(pl).mFirstUnit.raw() } else { 0 };
        while u != 0 {
            let cx = crate::gamecpp::records::complex_of(u);
            let attacker = if cx != 0 { crate::gamecpp::records::unit_handle_opt(cxf(cx).mLastAttacker) } else { 0 };
            if !(attacker == 0 || world_unit(unit_id(attacker)) == attacker || dead.contains(&attacker)) {
                dead.push(attacker);
            }
            u = crate::gamecpp::records::unit_next(u);
        }
    }
    for p in 0..players as u64 {
        let pl = player(p);
        let mut u = if pl != 0 { pobj(pl).mFirstUnit.raw() } else { 0 };
        while u != 0 {
            let cx = crate::gamecpp::records::complex_of(u);
            let queues = if cx != 0 { crate::gamecpp::gameops_direct::cx_num_goal_queues(cx, &[], &[]) } else { 0 };
            for q in 0..queues {
                let goals = super::goal_queue(cx, q as usize).len() as i64;
                for g in 0..goals {
                    let goal = super::goal_queue(cx, q as usize).goal(g as usize).unwrap_or(0) as P;
                    let attack = super::goal_cast(goal, 2);
                    if attack != 0 {
                        add_held_ghost(
                            ee_sim::combat::goal_attack::ee_combat_attack_of(attack as u64).target as P,
                            &mut dead,
                            &mut simple,
                        );
                    } else {
                        let gather = crate::gamecpp::gameops_direct::pw_gather_goal(goal);
                        if gather != 0 {
                            let (resource, storage) = crate::gamecpp::gameops_direct::pw_gather_units(gather);
                            add_held_ghost(resource, &mut dead, &mut simple);
                            add_held_ghost(storage, &mut dead, &mut simple);
                        }
                    }
                }
            }
            u = crate::gamecpp::records::unit_next(u);
        }
    }
    (dead, simple)
}

/// The ids of a player's tech tree nodes (`GetNodeIDs`), with the tree (0 for none).
fn tree_ids(pl: P) -> (P, Vec<i32>) {
    let tree = if pl != 0 { crate::tech_tree::objects::player_tree(pl) } else { 0 };
    let ids = if tree != 0 { crate::tech_tree::host::node_ids(tree) } else { Vec::new() };
    (tree, ids)
}

/// 0.282 (EESaveHasTechAllowed): per player, the sorted ids of its tech nodes that are not allowed (EETechTreeNode::
/// mIsAllowed false); they go back at the first tick, after the load's own passes.
fn save_tech_allowed(file: Pf) -> i64 {
    let players = num_players();
    let mut r = file.write_ulong(players);
    let mut p = 0;
    while p < players && r == PF_OK {
        let (tree, ids) = tree_ids(player(p as u64));
        let mut off: Vec<i32> = Vec::new();
        for &id in &ids {
            let node = crate::tech_tree::objects::get(tree, id as i32);
            if node.is_some_and(|n| !crate::tech_tree::objects::allowed(n)) {
                off.push(id);
            }
        }
        off.sort();
        r = file.write_ulong(off.len() as u32);
        let mut k = 0;
        while k < off.len() && r == PF_OK {
            r = file.write_long(off[k]);
            k += 1;
        }
        p += 1;
    }
    r
}

fn apply_tech_allowed(lists: &[Vec<i32>]) {
    let players = num_players() as usize;
    for (p, off) in lists.iter().enumerate().take(players) {
        let (tree, ids) = tree_ids(player(p as u64));
        if tree == 0 {
            continue;
        }
        for &id in &ids {
            if let Some(node) = crate::tech_tree::objects::get(tree, id as i32) {
                crate::tech_tree::objects::set_allowed(node, off.binary_search(&id).is_err());
            }
        }
    }
}

fn load_tech_allowed(file: Pf, fixups: &LoadQueue) -> i64 {
    let mut lists: Vec<Vec<i32>> = Vec::new();
    let mut players: u32 = 0;
    let mut r = file.read_ulong(&mut players);
    let mut p = 0;
    while p < players && r == PF_OK {
        let mut count: u32 = 0;
        r = file.read_ulong(&mut count);
        let mut list = Vec::new();
        let mut k = 0;
        while k < count && r == PF_OK {
            let mut id: i32 = 0;
            r = file.read_long(&mut id);
            list.push(id);
            k += 1;
        }
        list.sort();
        lists.push(list);
        p += 1;
    }
    if r != PF_OK {
        return r;
    }
    fixups.after_load(LoadPhase::Restore, Box::new(move || apply_tech_allowed(&lists)));
    PF_OK
}

/// Take the map snapshot before any writes to the file.
fn save_tile_types(file: Pf) -> i64 {
    let (size, runs) = terrain_runs(map() as u64);
    let mut r = file.write_long(size);
    for (count, kind) in runs {
        if r != PF_OK {
            break;
        }
        r = file.write_ulong(count);
        if r == PF_OK {
            r = file.write_long(kind);
        }
    }
    r
}

fn load_tile_types(file: Pf, fixups: &LoadQueue) -> i64 {
    let mut size: i32 = 0;
    let mut r = file.read_long(&mut size);
    if r != PF_OK {
        return r;
    }
    if !(0..=0x4000).contains(&size) {
        return PF_BEYOND_END;
    }
    let total = (size * size) as usize;
    let mut types: Vec<i32> = Vec::with_capacity(total);
    while types.len() < total && r == PF_OK {
        let mut run: u32 = 0;
        let mut t: i32 = -1;
        r = file.read_ulong(&mut run);
        if r == PF_OK {
            r = file.read_long(&mut t);
        }
        if r == PF_OK && (run == 0 || run as usize > total - types.len()) {
            r = PF_BEYOND_END;
        }
        if r == PF_OK {
            types.extend(std::iter::repeat_n(t, run as usize));
        }
    }
    if r != PF_OK {
        return r;
    }
    restore_terrain(map() as u64, &types);
    fixups.after_load(LoadPhase::Restore, Box::new(move || restore_terrain(map() as u64, &types)));
    PF_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_restore_belongs_to_the_session_receiving_the_world_chunk() {
        let destination = std::sync::Arc::new(SharedWorld::default());
        let other = SharedWorld::default();
        {
            let mut ctx = PwCtx::loading(
                0,
                0,
                283,
                super::super::persistent::LoadDestination { owner: crate::sim_world::cell(), session: &destination },
            );
            assert!(std::ptr::eq(ctx.owner(), crate::sim_world::cell()));
            assert!(std::sync::Arc::ptr_eq(ctx.areas.as_ref().unwrap(), &destination.areas));
            ctx.after_load_ai_schedule(SavedSchedule::default());
        }
        other.fixups.run(|_| panic!("work leaked to another session"));
        let mut tasks = 0;
        destination.fixups.run(|_| tasks += 1);
        assert_eq!(tasks, 1);
        destination.fixups.run(|_| panic!("repeated restoration"));
    }

    #[test]
    fn saving_keeps_the_source_without_scheduling_load_callbacks() {
        let session = SharedWorld::default();
        let source = SaveWorld { owner: crate::sim_world::cell(), areas: session.areas.clone() };
        let ctx = PwCtx::saving(0, 0, 283, source);
        assert!(std::ptr::eq(ctx.owner(), crate::sim_world::cell()));
        assert!(std::sync::Arc::ptr_eq(ctx.areas.as_ref().unwrap(), &session.areas));
        assert!(ctx.fixups.is_none());
    }

    #[test]
    fn the_helper_fields_mirror_the_class() {
        // +0x1c..+0x3b on the 32-bit original: 0x20 bytes from mTimeOfDay
        let l = std::mem::size_of::<u32>();
        let f = EePWorldHelperFields::default();
        let base = &f as *const _ as usize;
        assert_eq!(&f.mUsingCarbon as *const _ as usize - base, if l == 4 { 0x1f } else { 0x2f });
        assert_eq!(&f.mHerdIDCounter as *const _ as usize - base, if l == 4 { 0x18 } else { 0x28 });
    }

    #[test]
    fn version_predicates_start_on_the_first_supported_minor() {
        use SaveFeature::*;
        for (feature, minor) in [
            (RunningState, 256),
            (RegionOrder, 257),
            (ExperimentTimers, 258),
            (Towns, 260),
            (Ghosts, 262),
            (ContinentRegions, 263),
            (ResourceState, 265),
            (TownAreas, 268),
            (PlayerUnitOrder, 270),
            (GhostResources, 272),
            (GoalGhosts, 275),
            (PathSearches, 276),
            (GraphSearches, 278),
            (ActiveGroups, 279),
            (TechAllowed, 282),
            (TileTypes, 283),
        ] {
            let mut ctx = PwCtx { minor: minor - 1, ..Default::default() };
            assert!(!ctx.has(feature), "{feature:?}");
            ctx.minor = minor;
            assert!(ctx.has(feature), "{feature:?}");
        }
    }
    #[test]
    fn area_effects_only_handles_its_own_section() {
        use WorldPart::*;
        for part in [
            PathRunning,
            AreaEffects,
            ExperimentTimers,
            Towns,
            ContinentRegions,
            ResourceState,
            PathSearches,
            ActiveGroups,
            GraphSearches,
            TechAllowed,
            TileTypes,
        ] {
            assert_eq!(
                area_effects_part(&PwCtx::default(), std::ptr::null_mut(), true, part).is_some(),
                part == AreaEffects
            );
        }
    }
}
