//! TEST ONLY: EE-SIM reads and drives screen models under the frame lock
//! (the visible screen, its name, a click, the lobby's combos,
//! the screens' lists, the control of a screen event), the physics' clock, the editor's presence, the idle human's
//! set-up, the save request, the platform switches, --flare and --volcano, the rules' overrides, the AI manifest's
//! ids, a unit class's value, and the simulation capture's sweeps (the five minutes' and the end's: the combat
//! formulas', the unit-list target search's, the missiles', EEMap's sight).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::gamecpp as gc;
use std::ffi::c_void;

use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};

use crate::iced_ui::ScreenId;
use crate::screens::ui_ids::{EELoadGameControl, EESinglePlayerLoadGameControl};

use super::host::*;
use super::sim_ops::{h, hd, hf, EeSimDriverSim as O, UiLock};

/// cbindgen:ignore
mod sys {
    pub(crate) use ee_sim::netmsg::decisions::capture_unit_sweeps;
}

use crate::gamecpp::{calamity_capture, stats_capture, tech_capture};
use ee_sim::app::capture as cap;

/// `kSightSnapshot` (ee/EESightCapture.h): the minute's whole-map sight record.
use ee_sim::app::sight_capture::Sight::Snapshot as SIGHT_SNAPSHOT;

/// `EESimCaptureRecord::Only(tag)` (0 clears it).
fn capture_only(recording: &cap::Recording, tag: i64) {
    let tag = tag as u32;
    if tag != 0 {
        recording.only(&[tag]);
    } else {
        recording.only(&[]);
    }
}

const FORM_LOBBY: u32 = 26;
const CAMPAIGN_SCENARIO_LIST: u32 = 2; // the campaign scenario select form's scenario list

/// The visible screen, including model-backed dialogs over the game or editor.
pub fn top_form() -> u32 {
    let _lock = UiLock::hold();
    crate::iced_ui::fixture_navigation().last().copied().unwrap_or_default()
}

/// The driver's timeout diagnostic identifies the same screen as top_form.
pub fn top_form_class() -> String {
    ScreenId::from_form(top_form()).map_or_else(|| "none".to_owned(), |id| format!("{id:?}"))
}

/// The control's trigger fired: 0, 1 the form is not on top or has no such control, 2 the control has no trigger.
pub fn click(form: u32, index: u32) -> i32 {
    let _lock = UiLock::hold();
    // the model-backed lobby's button: released on its model, its event run
    #[cfg(not(test))]
    if form == FORM_LOBBY && crate::iced_ui::nav_top_form() == Some(FORM_LOBBY) {
        crate::screens::lobby_form_ffi::act(index, crate::screens::lobby_model::LobbyAct::Click);
        return 0;
    }
    match crate::iced_ui::nav_click(form, index) {
        Some(true) => 0,
        Some(false) => 2,
        None => 1,
    }
}

/// The lobby combo's lines and selection; None when the control is not a combo on the lobby. The lobby's form is
/// model-backed (`screens::lobby_model`): its combos are the model's while its screen tops the screen stack.
pub fn combo_lines(index: i32) -> Option<(Vec<String>, i32)> {
    let _lock = UiLock::hold();
    if crate::iced_ui::nav_top_form() != Some(FORM_LOBBY) {
        return None;
    }
    let control = u32::try_from(index).ok()?;
    crate::iced_ui::with_lobby(|m| {
        let c = m.control(control);
        let lines = c.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect();
        let (ok, selection) = c.current();
        Some((lines, if ok { selection as i32 } else { -1 }))
    })
}

/// Pick a line through the same model action as the rendered lobby.
pub fn combo_select(index: i32, line: u32) -> bool {
    let _lock = UiLock::hold();
    let Ok(control) = u32::try_from(index) else { return false };
    if crate::iced_ui::nav_top_form() != Some(FORM_LOBBY) {
        return false;
    }
    #[cfg(not(test))]
    crate::screens::lobby_form_ffi::act(control, crate::screens::lobby_model::LobbyAct::Pick(line));
    #[cfg(test)]
    let _ = (control, line);
    true
}

/// A screen's list's lines and selection (the campaign's list: the selection only when the list has one; the file
/// lists: as it is written); None when it is not on top.
pub fn list_lines(which: i32) -> Option<(Vec<String>, u32)> {
    let _lock = UiLock::hold();
    // (the screens are model-backed: their lists are their models', iced_ui::nav)
    let (screen, control) = screen_list(which)?;
    let (lines, selection) = crate::iced_ui::nav_list(screen, control)?;
    let lines = lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect();
    Some((lines, selection.unwrap_or(0xffff_ffff)))
}

/// The screen and the list of `which` (`EE_SIM_DRIVER_LIST_*`): the single player load screen's file list, the lobby's
/// play scenario screen's (the load screen, form 4), the campaign scenario select screen's scenarios.
fn screen_list(which: i32) -> Option<(ScreenId, u32)> {
    Some(match which {
        EE_SIM_DRIVER_LIST_LOAD => (ScreenId::LoadSave, EESinglePlayerLoadGameControl::kSPLoadGameFileListBox as u32),
        EE_SIM_DRIVER_LIST_SCENARIO => (ScreenId::InGameLoad, EELoadGameControl::kLoadGameLoadFileListBox as u32),
        EE_SIM_DRIVER_LIST_CAMPAIGN => (ScreenId::CampaignScenario, CAMPAIGN_SCENARIO_LIST),
        _ => return None,
    })
}

/// A screen's list's selection changed (as its keys do); false when it is not on top.
pub fn list_select(which: i32, line: u32) -> bool {
    let _lock = UiLock::hold();
    screen_list(which).is_some_and(|(screen, control)| crate::iced_ui::nav_list_select(screen, control, line))
}

/// The control of the form on top whose trigger is the screen event `code` (-1: none, or another form).
pub fn control_with_event(form: u32, code: u32) -> i32 {
    let _lock = UiLock::hold();
    crate::iced_ui::nav_event_control(form, code).map_or(-1, |control| control as i32)
}

fn sample_physics<R>(
    absent: R,
    sample: impl FnOnce(EeSimDriverPhysics, &ee_sim::world::game_hooks::SharedWorld) -> R,
) -> R {
    let handle = gc::globals::get!(gPhysics) as usize;
    if handle == 0 {
        return absent;
    }
    let object = gc::records::physics_obj(handle);
    let saved = object.shared.clock.saved();
    sample(
        EeSimDriverPhysics {
            present: true,
            timer_running: object.rts.timer_running(),
            game_over: saved.mGameOver as i64 != 0,
            game_ms: saved.mGameTime as i32,
            pt: saved.mNumTicksDone,
        },
        &object.shared,
    )
}

pub fn physics() -> EeSimDriverPhysics {
    sample_physics(Default::default(), |state, _| state)
}

pub fn loaded_physics() -> (EeSimDriverPhysics, Option<std::sync::Arc<ee_sim::world::game_hooks::LoadQueue>>) {
    sample_physics(Default::default(), |state, shared| (state, Some(shared.fixups.clone())))
}

/// The scenario editor on top with a map.
pub fn editor_up() -> bool {
    let _lock = UiLock::hold();
    crate::iced_ui::fixture_navigation().last() == Some(&crate::iced_ui::FORM_SCENARIO_EDITOR)
        && !gc::records::g_rts().mMap.is_null()
}

/// The idle human as the harness's civilization pre-empt leaves it (ai_game.py: the civilization builder opened and
/// cancelled): the civilization timer sends its messages but opens no form, and the computers' civilizations are not
/// locked at its expiry. With `human_out`, allied both ways with every computer from the start: the computers'
/// attack choice prefers a human, and the classic's early raids went to this seat, which never fights back (the
/// computers stay at war with each other; an observer seat, or its units removed, ends the single-player game at
/// once).
pub fn prepare_human(human_out: bool) {
    let human = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    if ee_sim::world::player_fields::with_player_fields_mut(human as u64, |saved, _| {
        saved.mCivilizationChosen = true;
        saved.mCivilizationLocked = true;
    })
    .is_none()
    {
        return;
    }
    if !human_out {
        return;
    }
    for i in 1..h(O::NumPlayers, 0, &[]) {
        let other = crate::tech_tree::objects::world_player(i);
        if other == 0 || other == human {
            continue;
        }
        h(O::PlayerSetStance, human, &[other as i64]);
        h(O::PlayerSetStance, other, &[human as i64]);
    }
}

/// A --save-at request, as EEPhysics::AutoSave sends one (but quiet and not an autosave: no autosave is trimmed, the
/// preferences are not written). It runs at the start of the next communications tick that carries it (EEPhysics::
/// Tick: DrainInput executes it, ServeLoadSaveRequests saves), between two communications ticks.
pub fn request_save(name: &str) {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    let tick = i64::from(crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed));
    let time = i64::from(ee_base::time::ee_time_get());
    // load, quiet, tick, time, auto-save, the wait id, the name
    let values = [
        V::integer(0),
        V::integer(1),
        V::integer(tick),
        V::integer(time),
        V::integer(0),
        V::integer(0),
        V::string(name.as_bytes()),
    ];
    let message = new_record(ee_sim::message_ids::EEMessageID::kMessageLoadOrSaveGame as u8, &values) as usize;
    h(O::SendToAllAndWait, message, &[]);
    h(O::DerefMessage, message, &[]);
}

/// The platform switches (`gPlatSimMode` on). No fixed ports by default: a pair checked free at start could be taken
/// by another process (another sim, a connection's ephemeral port) before the random-map screen's local server bound
/// it; that server then was not published and its first input crashed (NERecordPlayback::Process on its NULL
/// recorder).
pub fn set_switches(s: &EeSimDriverSwitches) {
    use ee_base::plat_core::sim as plat;
    plat::gPlatSimMode.set(1);
    plat::gPlatSimSeedSet.set(s.seed_set); // a loaded game: the file's seed, as the game loads it
    plat::gPlatSimSeed.set(s.seed);
    plat::gPlatSimNoHumanDefeat.set(s.no_human_defeat);
    h(O::SetScenarioDialogs, 0, &[s.scenario_dialogs as i64]);
    // kPlatSimAnyPort (-1): every port the protocol binds 0
    plat::gPlatSimPortOffset.set(if s.port_offset >= 0 { s.port_offset } else { -1 });
    // the "Age of AI" map's start kind (upstream's map_start setting; a file's own when -1)
    ee_sim::rmap::game::set_aoi_start_override(s.map_start);
}

/// --map-start 1: per player, its first town's buildings standing (the TOWN start's Capitol, granary, farms, houses,
/// production buildings, Temple/Hospital/University, the mine's Settlement and towers).
pub fn town_report() -> Vec<(u32, Vec<(String, u32)>)> {
    const NAMES: [&str; 16] = [
        "b_capitol",
        "b_granary",
        "b_farm",
        "b_house",
        "b_barracks",
        "b_archery_range",
        "b_stable",
        "b_siege_factory",
        "b_temple",
        "b_hospital",
        "b_university",
        "b_settlement",
        "b_guard_tower_paleo",
        "b_guard_tower_copper",
        "b_guard_tower_bronze",
        "b_guard_tower_middle",
    ];
    let ids: Vec<u32> = NAMES.iter().map(|n| crate::gamecpp::db_text::class_by_name(n.as_bytes()).max(0) as u32).collect();
    let players = h(O::NumPlayers, 0, &[]) as u32;
    let mut out = Vec::new();
    for player in 1..=players {
        let mut counts = vec![0u32; NAMES.len()];
        crate::sim_world::with_world(|w| {
            for (_, u) in w.units().iter() {
                if (u.rts.mUnitID >> 24) != player || u.unit.mHitPoints <= 0 {
                    continue;
                }
                let Some(cid) = u.unit.mUnitClass else { continue };
                let Some(c) = w.class(cid) else { continue };
                if let Some(i) = ids.iter().position(|&id| id == c.fields.mUnitType) {
                    counts[i] += 1;
                }
            }
        });
        let mut got = Vec::new();
        for (i, n) in counts.iter().enumerate() {
            if *n > 0 {
                got.push((NAMES[i].to_string(), *n));
            }
        }
        out.push((player, got));
    }
    out
}

/// --map-start: per player, the transports, the citizens and how many are aboard (the landfall start's safe point).
pub fn landfall_report() -> Vec<(u32, u32, u32, u32)> {
    let players = h(O::NumPlayers, 0, &[]) as u32;
    let mut out = Vec::new();
    for player in 1..=players {
        let (ships, citizens, aboard) = crate::sim_world::with_world(|w| {
            let (mut ships, mut citizens, mut aboard) = (0u32, 0u32, 0u32);
            for (_, u) in w.units().iter() {
                if (u.rts.mUnitID >> 24) != player || u.unit.mHitPoints <= 0 {
                    continue;
                }
                let Some(cid) = u.unit.mUnitClass else { continue };
                let Some(c) = w.class(cid) else { continue };
                if c.fields.mCategory == 0x12 || c.fields.mCategory == 0x21 {
                    ships += 1;
                } else if c.fields.mCategory == 6 {
                    citizens += 1;
                    if u.complex.mContainer.is_some() {
                        aboard += 1;
                    }
                }
            }
            (ships, citizens, aboard)
        });
        out.push((player, ships, citizens, aboard));
    }
    out
}

/// `gPlatSimNoHumanDefeatHits`; a negative argument reads, 0 clears.
pub fn no_human_defeat_hits(op: i32) -> i32 {
    use ee_base::plat_core::sim::gPlatSimNoHumanDefeatHits as hits;
    if op == 0 {
        hits.set(0);
    }
    hits.get()
}

// the world constants the sweeps read (include/ee/EEWorldConstants.h: kWorldConversionFaithCost, ...)
pub(super) const WORLD_CONVERSION_FAITH_COST: u32 = 46;
pub(super) const WORLD_WONDER_SIGHT_RADIUS: u32 = 74;
pub(super) const WORLD_TRADE_RATE_STONE_IRON: u32 = 91;
pub(super) const WORLD_TRADE_RATE_FOOD_WOOD: u32 = 92;

/// gPhysics' saved block (EE-SIM's reads while the physics lives).
pub(super) fn physics_record() -> ee_sim::units::physics_save::EeUnitsPhysicsSaved {
    crate::gamecpp::records::g_physics_saved()
}

/// `gWorldTable`'s row `id`.
fn world(id: u32) -> ee_data::tables::EeDataWorldEntry {
    ee_data::tables::ee_data_world_entry(id)
}

/// The player's first living building (0: none).
fn first_building(player: u32) -> usize {
    let p = crate::tech_tree::objects::world_player(player as i64);
    let mut u = if p != 0 { gc::pobj(p).mFirstUnit.raw() } else { 0 };
    while u != 0 {
        if crate::gamecpp::records::un(u).mComplexUnit.is_some()
            && (crate::gamecpp::records::un(u).mHitPoints as i64) as i32 > 0
            && h(O::UnitIsBuilding, u, &[]) != 0
        {
            return u;
        }
        u = crate::gamecpp::records::unit_next(u);
    }
    0
}

/// the first land soldier `player` has on the map (a class of category 5 with attack; not a building): (unit, x, y).
/// The unit id's top byte is the owner, so the world arena (not the player's mFirstUnit list, which the computer
/// players' units are not in for this scan) finds it.
fn first_soldier(player: u32) -> (usize, i32, i32) {
    crate::sim_world::with_world(|w| {
        for (id, u) in w.units().iter() {
            if (u.rts.mUnitID >> 24) != player {
                continue;
            }
            let Some(cid) = u.unit.mUnitClass else { continue };
            let Some(c) = w.class(cid) else { continue };
            if c.fields.mCategory == 5
                && c.fields.mAttack > 0
                && u.unit.mHitPoints > 0
                && u.unit.mComplexUnit.is_some()
                && u.rts.mTileX != -10000
            {
                return (w.units().handle_of(id).unwrap_or(0) as usize, u.rts.mTileX, u.rts.mTileY);
            }
        }
        (0, 0, 0)
    })
}

/// --contact: the nearest pair of the computer players' soldiers ordered to their middle (a forced contact for the
/// counter/escort/creep paths): the units moved
pub fn contact() -> u32 {
    let mut sol = Vec::new();
    for p in 2..h(O::NumPlayers, 0, &[]) {
        let (u, x, y) = first_soldier(p as u32);
        if u != 0 {
            sol.push((p as u32, u, x, y));
        }
    }
    if sol.len() < 2 {
        return 0;
    }
    let mut bi = (0usize, 1usize);
    let mut bd = i64::MAX;
    for i in 0..sol.len() {
        for j in i + 1..sol.len() {
            let dx = i64::from(sol[i].2 - sol[j].2);
            let dy = i64::from(sol[i].3 - sol[j].3);
            let d = dx * dx + dy * dy;
            if d < bd {
                bd = d;
                bi = (i, j);
            }
        }
    }
    let mx = (sol[bi.0].2 + sol[bi.1].2) / 2;
    let my = (sol[bi.0].3 + sol[bi.1].3) / 2;
    for k in [bi.0, bi.1] {
        let unit = sol[k].1;
        ee_sim::units::eu_body::game::move_to(unit as u64, (i64::from(mx), i64::from(my)), true);
    }
    2
}

/// --spawn: a unit of the data's `unit_type` for `player` at the tile (the class's CreateUnit, as a scenario
/// effect's create / upstream's `spawn` test command): the id, 0 when the type or the player is not there.
pub fn spawn_unit(player: u32, unit_type: &str, x: i32, y: i32) -> u32 {
    let class_id = crate::gamecpp::db_text::class_by_name(unit_type.as_bytes());
    if class_id < 0 || class_id as usize >= crate::sim_world::with_world(|w| w.unit_classes().len()) {
        return 0;
    }
    let class = crate::tech_tree::objects::class_at(i64::from(class_id));
    if class == 0 {
        return 0;
    }
    // the editor's place: `CreateUnitAt` with the tile's transformation (the full class body: the map tile and
    // region chains, the id and the player), as EESEAPlaceUnit::Place's SEP_CREATE does
    let mut mat = ee_base::math::types::GeTransformation::IDENTITY.m;
    mat[0][3] = x as f32;
    mat[1][3] = y as f32;
    let unit = ee_sim::units::uck_dispatch::game::create_unit_at(class as u64, 0, Some(mat), i64::from(player), 0);
    if unit == 0 {
        return 0;
    }
    // the seam's units are long-lived: a spawned pair fights at once and one is gone before the minute's look
    ee_sim::units::eu_body::game::set_hit_points(unit as u64, 1_000_000);
    unit as u32
}

/// --flare: the idle human's flare at the building, told to the human's allies as EEMSendFlare::Execute tells them
/// (EEPlayer::FlareReceived): the AIs' answer to an ally's flare, which no computer sends.
pub fn flare(player: u32) -> EeSimDriverSpot {
    let human = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let spot = first_building(player);
    if human == 0 || spot == 0 {
        return EeSimDriverSpot::default();
    }
    let (x, y) = (
        (crate::gamecpp::records::rts(spot).mTileX as i64) as i32,
        (crate::gamecpp::records::rts(spot).mTileY as i64) as i32,
    );
    let allies: Vec<usize> =
        ee_sim::units::player_lists::player_list(human as u64, ee_sim::units::player_lists::PlayerList::Allies)
            .into_iter()
            .map(|a| a as usize)
            .collect();
    for &a in &allies {
        // SAFETY: two live players
        ee_sim::units::player_kind::ee_units_player_flare_received(
            a as *mut std::ffi::c_void,
            human as *mut std::ffi::c_void,
            x as i32,
            y as i32,
        );
    }
    EeSimDriverSpot { found: true, x, y, count: allies.len() as u32 }
}

/// --volcano: a volcano (the calamity class 9, no caster) cast 6 tiles off the building for that player.
pub fn volcano(player: u32) -> EeSimDriverSpot {
    let spot = first_building(player);
    if spot == 0 {
        return EeSimDriverSpot::default();
    }
    use crate::gamecpp::records::{read_unit, UnitKey};
    use ee_sim::tech::calamity_record::{CastOrder, CastTarget};
    let Some((x, y, pending)) = read_unit(UnitKey::Handle(spot), |world, unit| {
        let x = unit.rts.mTileX + 6;
        let y = unit.rts.mTileY + 6;
        let order = CastOrder { class: 9, caster: u32::MAX, player, target: CastTarget::Location(x, y) };
        Some((x, y, order.prepare(world)))
    }) else {
        return EeSimDriverSpot::default();
    };
    let cast = pending.is_some_and(|order| order.execute());
    EeSimDriverSpot { found: true, x, y, count: if cast { 1 } else { 0 } }
}

/// The volcano's boulders on the map (every player's volcano projectiles' ids).
pub fn volcano_boulders() -> Vec<u32> {
    let boulder = EEUnitTypeID::kUnitTypeVolcanoProjectile as i64;
    let mut out = Vec::new();
    for i in 0..h(O::NumPlayers, 0, &[]) {
        let p = crate::tech_tree::objects::world_player(i);
        let mut u = if p != 0 { gc::pobj(p).mFirstUnit.raw() } else { 0 };
        while u != 0 {
            if h(O::UnitType, u, &[]) == boulder {
                out.push(gc::unit_id(u) as u32);
            }
            u = crate::gamecpp::records::unit_next(u);
        }
    }
    out
}

/// A rules override (EE-SIM --set; was EERulesAddOverride): Ok, else the problem.
pub fn rules_add(text: &str) -> Result<(), String> {
    ee_data::rules::add_override(text.as_bytes()).map_err(|e| String::from_utf8_lossy(&e).into_owned())
}

/// The overrides that changed nothing, each with the reason (was EERulesOverrideProblems).
pub fn rules_problems() -> Vec<String> {
    ee_data::rules::override_problems().iter().map(|p| String::from_utf8_lossy(p).into_owned()).collect()
}

/// The world's map and lock-ready flag (`gWorld.mMap`, [`crate::sim_world::is_lock_ready`]; `0` and `false` before the
/// world is made, and in a unit test).
pub fn world_map_and_lock() -> (usize, bool) {
    #[cfg(not(test))]
    {
        use crate::rts::world::WorldCpp;
        let world = crate::gamecpp::global_objects::gWorld.as_mut_ptr() as usize;
        let r: &ee_sim::records::EeRtsWorldFields =
            crate::gamecpp::records::at_head_mut(ee_base::shim::ShimFfi.fields(world) as usize, 0);
        (r.mMap as usize, crate::sim_world::is_lock_ready())
    }
    #[cfg(test)]
    (0, false)
}

/// The saved game's (0) or the scenario's (1) file extension (`gSavedGameExtension`, `gScenarioExtension`: constants
/// Empire Earth.cpp constructs).
pub fn extension(which: i32) -> &'static str {
    if which == 0 {
        ".ees"
    } else {
        ".scn"
    }
}

/// `gUserInterface->PostCancelGame()` (0x412).
pub fn cancel_game() {
    #[cfg(not(test))]
    crate::screens::post_if_ui(0x412);
}

/// The player's wonder count (`GetNumWonderUnits`: its wonders' list, ee_sim player_lists.rs).
pub fn wonders(player: u64) -> i32 {
    use ee_sim::units::player_lists::{player_op, ListOp, PlayerList};
    player_op(player, PlayerList::Wonders, ListOp::Len) as i32
}

/// The AI manifest's ids.
pub fn engine_ids() -> Vec<String> {
    crate::cp_engine::engine_ids()
}

/// A unit class's value in a sample: the cost of the player's tech node of the class's technology, every resource.
pub fn unit_value(player: u64, technology: i32, unit_type: u32) -> i32 {
    let tree = crate::tech_tree::objects::player_tree(player as usize);
    let node = if tree != 0 { crate::tech_tree::objects::get(tree, technology) } else { None };
    let mut value: i32 = 0;
    if let Some(node) = node.filter(|&n| crate::tech_tree::objects::has_data(n)) {
        for r in 2..=6 {
            // kResourceFood .. kResourceIron
            value = value.wrapping_add(crate::tech_tree::objects::ee_gamecpp_tech_obj_cost(
                node,
                r as i32,
                unit_type as i32,
                1.0,
            ));
        }
    }
    value
}

// ------------------------------------------------------------------------------------------------ the sweeps

fn tag(name: &[u8; 4]) -> i64 {
    u32::from_le_bytes(*name) as i64
}

fn capture_only_list(recording: &cap::Recording, tags: &[i64]) {
    let list: Vec<u32> = tags.iter().map(|&t| t as u32).collect();
    recording.only(&list);
}

/// `EEGetRules()`'s Rust owner (`EERules::mRust`: the C++ mirror's values).
fn rules() -> std::sync::RwLockReadGuard<'static, ee_data::rules::Rules> {
    ee_data::ffi::game_rules()
}

/// The combat formulas' sweep of the simulation capture (combat_sweep.rs, over the world views).
fn combat_capture_sweep(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    token: &ee_sim::world::WorldRead,
    view: ee_sim::world::WorldView<'_>,
    shared: &ee_sim::world::game_hooks::SharedWorld,
) {
    let clock = shared.clock.saved();
    let sweep = super::combat_sweep::EeSimDriverCombatSweep {
        recording: &shared.recording,
        tick_ms: clock.mTickTimeMs as i32,
        tick_seconds: clock.mTickSeconds,
        regeneration_interval: rules().combat.regeneration_interval,
        conversion_faith_cost: world(WORLD_CONVERSION_FAITH_COST).mLongValue,
    };
    super::combat_sweep::ee_sim_driver_combat_sweep(owner, &sweep, token, view);
}

/// The list search keeps missiles and torpedoes but excludes priests.
fn armed_units(player: usize) -> Vec<usize> {
    let mut all = Vec::new();
    let mut u = if player != 0 { gc::pobj(player).mFirstUnit.raw() } else { 0 };
    while u != 0 {
        let c = crate::gamecpp::records::complex_of(u);
        if c != 0
            && (crate::gamecpp::records::un(u).mHitPoints as i64) as i32 > 0
            && crate::gamecpp::records::un(u).mStats.is_some()
            && h(O::ComplexOnMap, c, &[]) != 0
            && (crate::gamecpp::records::rts(c).mTileX as i64) as i32 != -10000
            && hd(O::ComplexAttack, c, &[], &[]) > 0.0
            && h(O::ComplexIsPriest, c, &[]) == 0
        {
            all.push(c);
        }
        u = crate::gamecpp::records::unit_next(u);
    }
    all
}

/// The unit-list target search's sweep (CBSL). No game of the capture profiles reaches EESearchTargetAlongList
/// (only anti-air ammunition 0x3c does, through EEFindNearbyTarget), so with EE_SIM_CAPTURE on it runs once, when the
/// game ends, over each player's newest 64 armed units on the map (priests left out: a list unit without a complex
/// unit reaches CanAttackClass through NULL there, as in the original): at the unit's tile, and two tiles off with
/// half the range again. Only its CBSL records are written (not the CBAF, CBLB, CBDP, CBHD records of the tests it
/// calls), and each unit's ignored targets are put back after it (IgnoreTarget, the expired entries' erase): the game
/// is over and no other record follows it.
fn list_search_sweep(recording: &cap::Recording) {
    capture_only(recording, tag(b"CBSL"));
    for p in 1..h(O::NumPlayers, 0, &[]) {
        let player = crate::tech_tree::objects::world_player(p);
        if player == 0 {
            continue;
        }
        let all = armed_units(player);
        let first = all.len().saturating_sub(64);
        for &a in &all[first..] {
            let saved = crate::gamecpp::records::cx(a).mIgnoredTargets.clone();
            let (x, y) =
                ((crate::gamecpp::records::rts(a).mTileX as i64), (crate::gamecpp::records::rts(a).mTileY as i64));
            hf(O::SearchAlongList, a, &[x, y], &[1.0]);
            crate::gamecpp::records::cx(a).mIgnoredTargets.clone_from(&saved);
            let (x, y) =
                ((crate::gamecpp::records::rts(a).mTileX as i64), (crate::gamecpp::records::rts(a).mTileY as i64));
            hf(O::SearchAlongList, a, &[x + 2, y - 2], &[1.5]);
            crate::gamecpp::records::cx(a).mIgnoredTargets = saved;
        }
    }
    capture_only(recording, 0);
}

#[test]
fn missile_classes_keep_slot_order_and_the_first_launcher() {
    use ee_sim::{ids::ClassId, world::UnitClass};
    let mut world = ee_sim::World::new();
    let table = world.unit_classes_mut();
    let mut missile = UnitClass::new();
    missile.fields.mCategory = EEUnitCategory::kUnitCategoryMissile as _;
    let id = ClassId::new(7);
    let launched = table.insert(id, missile) as usize;
    let mut torpedo = UnitClass::new();
    torpedo.fields.mCategory = EEUnitCategory::kUnitCategoryTorpedo as _;
    let unarmed = table.insert(ClassId::new(2), torpedo) as usize;
    let mut launcher = |i| {
        let mut class = UnitClass::new();
        class.links.mProjectileClass = Some(id);
        table.insert(ClassId::new(i), class) as usize
    };
    launcher(9);
    let first = launcher(3);
    assert_eq!(missile_launchers(table), [(unarmed, 0), (launched, first)]);
}

/// Select the first launcher in slot order for each projectile. Only handles
/// survive the read since creation and impact callbacks can mutate the world.
fn missile_launchers(table: &ee_sim::world::unit_class::UnitClassTable) -> Vec<(usize, usize)> {
    let mut first = vec![0; table.len()];
    for (_, class) in table.iter() {
        if let Some(slot) = class.links.mProjectileClass.and_then(|id| first.get_mut(id.index())) {
            if *slot == 0 {
                *slot = class.as_handle() as usize;
            }
        }
    }
    table
        .iter()
        .filter_map(|(id, class)| {
            let category = class.fields.mCategory as i64;
            (category == EEUnitCategory::kUnitCategoryMissile as i64
                || category == EEUnitCategory::kUnitCategoryTorpedo as i64)
                .then(|| (class.as_handle() as usize, first[id.index()]))
        })
        .collect()
}

/// The class catalog and the published player chains belong to one world.
/// Release the arena before firing the first shot, which can change both lists.
#[derive(Default)]
struct MissileRoster {
    missiles: Vec<(usize, usize)>,
    armed: Vec<Vec<usize>>,
}
impl ee_sim::world::view::PlayerUnitScan for MissileRoster {
    fn begin(&mut self, world: &ee_sim::World, _: Option<&ee_sim::world::WorldView<'_>>) -> bool {
        self.missiles = missile_launchers(world.unit_classes());
        true
    }
    fn player<'a>(
        &mut self,
        world: &'a ee_sim::World,
        _: usize,
        units: impl Iterator<Item = ee_sim::world::UnitView<'a>>,
    ) {
        let mut armed = Vec::new();
        for unit in units {
            let Some(c) = unit.complex_unit_in(world) else { continue };
            if unit.hit_points() <= 0
                || unit.unit_fields().mStats.is_none()
                || !c.has_tile_node()
                || c.tile_xy().0 == -10000
            {
                continue;
            }
            if !c.stats().is_some_and(|stats| stats.upgrade().fields.mAttack > 0.0) {
                continue;
            }
            let Some(class) = c.class_in(world) else { continue };
            if ![EEUnitCategory::kUnitCategoryMissile as u64, EEUnitCategory::kUnitCategoryTorpedo as u64]
                .contains(&class.category())
            {
                armed.push(c.handle() as usize);
            }
        }
        if !armed.is_empty() {
            self.armed.push(armed);
        }
    }
}

/// The missile sweep (CBMA, CBMH and the impact tests' records). No game of the capture profiles flies a missile
/// (EEPMMissile: the missile and torpedo classes), so with EE_SIM_CAPTURE and --missile-sweep (the capture's missile
/// profile: the oracle's game, its own golden digests of those tags), when the game ends (after the unit-list
/// search's sweep), each player's newest four armed units on the map launch one missile of every missile and torpedo
/// class at the newest armed unit of the next player: the missile is created on the unit's tile 1.5 above it, its
/// launcher class the first class that fires it (else the unit's), alternately at the unit (attack unit) and at its
/// position (attack ground), launched as LaunchShot launches it (LaunchProjectile; a class without a launch delay
/// gets 0.3 s of boost so both steps fly) and put on the map as FlushWorld puts it (the queued placements, the
/// pending units). Then up to 120 ticks of the missile's update without its effects and sound: the physics model's
/// step, the flight time's count down, the water and ground impact tests (the first true ends it). Only the flight
/// steps' and impact tests' records are written, and no other thread's while it runs; the game is over and nothing
/// simulates after it.
fn missile_sweep(
    arena: &dyn ee_sim::world::game_hooks::GameWorld,
    token: &ee_sim::world::WorldRead,
    recording: &cap::Recording,
) {
    capture_only_list(recording, &[tag(b"CBMA"), tag(b"CBMH"), tag(b"CBGI"), tag(b"CBWI")]);
    recording.exclusive(true);
    let mut roster = MissileRoster::default();
    token.scan_player_units(ee_sim::world::view::PlayerSlots::Published, 1, &mut roster);
    let MissileRoster { missiles, armed } = roster;
    let mut p = 0;
    while armed.len() > 1 && p < armed.len() {
        let target = *armed[(p + 1) % armed.len()].last().unwrap();
        let units = &armed[p];
        let first = units.len().saturating_sub(4);
        for (i, &a) in units.iter().enumerate().skip(first) {
            for (k, &(class, launcher)) in missiles.iter().enumerate() {
                if (crate::gamecpp::records::un(target).mHitPoints as i64) as i32 <= 0
                    || (crate::gamecpp::records::rts(target).mTileX as i64) as i32 == -10000
                {
                    break;
                }
                let owner = crate::gamecpp::gameops_direct::un_player(a, &[], &[]) as usize;
                let created = h(
                    O::ClassCreateUnit,
                    class,
                    &[
                        (crate::gamecpp::records::rts(a).mTileX as i64),
                        (crate::gamecpp::records::rts(a).mTileY as i64),
                        gc::player_id(owner),
                        a as i64,
                    ],
                ) as usize;
                let m = if created != 0 {
                    crate::gamecpp::gameops_direct::un_get_complex(created, &[], &[]) as usize
                } else {
                    0
                };
                if m == 0 {
                    continue;
                }
                let mut start = super::sim_ops::location(a); // the unit's physical model's location
                start.m[2][3] += 1.5;
                crate::gamecpp::gameops_direct::pw_cx_set_placement(m, &start);
                crate::gamecpp::gameops_direct::cx_set_launcher_class(
                    m,
                    if launcher != 0 { launcher } else { crate::gamecpp::records::unit_class(a) },
                );
                crate::gamecpp::gameops_direct::cx_set_owner(m, &[a as i64], &[]);
                let mut at = [0f32; 3];
                h(O::ComplexPosition, target, &[at.as_mut_ptr() as i64]);
                let goal = if ((i + k) & 1) == 0 {
                    crate::gamecpp::gameops_direct::new_attack_unit(m, &[target as i64], &[])
                } else {
                    // the point goes by pointer (the old sim op's form), not in the float arguments
                    crate::gamecpp::gameops_direct::new_attack_ground(0, &[at.as_ptr() as i64, 0], &[])
                };
                h(O::ComplexSetGoal, m, &[goal]);
                crate::gamecpp::gameops_direct::cx_set_velocity(m, &[], &[crate::gamecpp::records::cx(a).mVelocity]);
                hf(O::ClassLaunchProjectile, class, &[m as i64], &at);
                if crate::gamecpp::records::cx(m).mFlightTime == 0 {
                    crate::gamecpp::gameops_direct::cx_set_flight_time(m, &[300], &[]);
                }
                // onto the map, as the next tick's EEPhysics::FlushWorld puts a launched shot
                ee_sim::units::placement::flush_in(arena);
                h(O::PlayerAddPendingUnits, owner, &[]);
                let mut t = 0;
                while t < 120
                    && (crate::gamecpp::records::rts(m).mTileX as i64) as i32 != -10000
                    && crate::gamecpp::records::cx(m).mGoalState.is_some()
                {
                    h(O::ClassStep, class, &[m as i64]);
                    let tick = physics_record().mTickTimeMs;
                    let elapsed = if tick != 0 { tick } else { 1 };
                    let flight = crate::gamecpp::records::cx(m).mFlightTime;
                    if flight != 0 {
                        crate::gamecpp::gameops_direct::cx_set_flight_time(
                            m,
                            &[if flight > elapsed { flight - elapsed } else { 0 } as i64],
                            &[],
                        );
                    }
                    if h(O::ClassWaterImpact, class, &[m as i64]) != 0
                        || h(O::ClassGroundImpact, class, &[m as i64]) != 0
                    {
                        break;
                    }
                    t += 1;
                }
            }
        }
        p += 1;
    }
    recording.exclusive(false);
    capture_only(recording, 0);
}

/// TSGT, MAPS, MAPK: the app profile's end sweep of EEMap's sight and out-of-synch checksum (ee/EESightCapture.h).
pub fn sight_capture_sweep(arena: &dyn ee_sim::world::game_hooks::GameWorld, recording: &cap::Recording) {
    if !recording.active() || gc::records::g_rts().mMap.is_null() {
        return;
    }
    let radius = world(WORLD_WONDER_SIGHT_RADIUS).mFloatValue;
    let map_size = (crate::gamecpp::records::world_map_rts().mSize as i64) as i32;
    let size = map_size as f32;
    let points = [[size * 0.5, size * 0.5], [5.5, 7.5], [size - 3.25, size * 0.3]];
    let n = gc::map::num_players() as u32;
    for p in 1..n {
        let player = crate::gamecpp::records::g_player(p as usize);
        if player == 0 {
            continue;
        }
        for point in &points {
            hf(O::MapAddSight, player, &[0], &[point[0], point[1], radius]);
            hf(O::MapAddSight, player, &[1], &[point[0] + 2.0, point[1] - 1.0, radius * 0.5]);
            hf(O::MapRemoveSight, player, &[0], &[point[0], point[1], radius]);
        }
        hf(O::MapRemoveSight, player, &[1], &[points[0][0] + 2.0, points[0][1] - 1.0, radius * 0.5]);
    }
    if n > 1 {
        let last = crate::gamecpp::records::g_player((n - 1) as usize);
        ee_sim::units::tile_sight_host::explore_unseen(last as u64);
        h(O::MapFogSeen, last, &[]);
    }
    // two full cycles of the checksum's 64 x 64 windows
    let bands = (map_size + 63) / 64;
    let map = crate::gamecpp::map::world_map() as *mut c_void;
    for _ in 0..2 * bands * bands + 1 {
        crate::gamecpp::map::ee_gamecpp_map_checksum(arena, recording, map);
    }
}

pub(super) fn capture_five_minutes(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    token: &ee_sim::world::WorldRead,
    shared: &ee_sim::world::game_hooks::SharedWorld,
) {
    ee_sim::formations::units::capture_sweep(token);
    if let Some(view) = token.view() {
        combat_capture_sweep(owner, token, view, shared);
    }
    tech_capture::capture_sweep(owner, token); // the tech trees' sweep (ee/EETechCapture.h)
    if let Some(env) = token
        .view()
        .and_then(|view| crate::gamecpp::persist_parts::calamity_owner(view.fields().get().mCalamityHelper as usize))
    {
        calamity_capture::ee_gamecpp_capture_calamity_sweep(&env.calamities);
    }
    // Read trade rates in resource order for the decision sweep.
    let rates = [
        1.0f32,
        1.0,
        world(WORLD_TRADE_RATE_FOOD_WOOD).mFloatValue,
        world(WORLD_TRADE_RATE_FOOD_WOOD).mFloatValue2,
        world(WORLD_TRADE_RATE_STONE_IRON).mFloatValue,
        1.0,
        world(WORLD_TRADE_RATE_STONE_IRON).mFloatValue2,
    ];
    crate::sim_world::check_capture(&shared.recording, sys::capture_unit_sweeps(owner, &rates));
}

pub(super) fn capture_minute(token: &ee_sim::world::WorldRead, shared: &ee_sim::world::game_hooks::SharedWorld) {
    let recording = shared.recording.as_ref();
    if recording.active() {
        shared.minimap.visit(|map| {
            crate::app::world_capture::ee_app_capture_minimap_snapshot(recording, &map.layers);
        });
    }
    ee_sim::app::sight_capture::whole(token, Some(recording), SIGHT_SNAPSHOT, 0, || {});
}

pub(super) fn close_scenario_dialog() {
    if h(O::DialogShowing, 0, &[]) != 0 {
        h(O::ShowDialogMessage, 0, &[]);
    }
}

/// The end of a game; `arg` 0: nothing swept, only the flush.
pub(super) fn end_sweep(
    arena: &dyn ee_sim::world::game_hooks::GameWorld,
    arg: i32,
    token: &ee_sim::world::WorldRead,
    shared: &ee_sim::world::game_hooks::SharedWorld,
) {
    let recording = &shared.recording;
    if arg & 2 != 0 {
        // the 3D effects' sweep alone (the game's own records held since its start)
        recording.hold(false);
        ee_render::gfx::effect_sweep::ee_gfx_effects_sweep(token);
        recording.flush_combat();
        recording.close();
        return;
    }
    if arg & 4 != 0 {
        // the active groups' sweep alone (the game's own records held since its start)
        recording.hold(false);
        ee_sim::units::ag_sweep::ee_units_ag_sweep(crate::gamecpp::message::group_marker, recording);
        recording.flush_combat();
        recording.close();
        return;
    }
    if arg & 1 != 0 {
        list_search_sweep(recording);
    }
    if arg & 8 != 0 {
        // EEMap's sight and out-of-synch checksum (MAPS, MAPK; their TSGT): no game reaches them. The changed sight
        // would reach the other threads: nothing records after it
        recording.flush_combat();
        capture_only_list(recording, &[tag(b"MAPS"), tag(b"MAPK"), tag(b"TSGT")]);
        recording.exclusive(true);
        sight_capture_sweep(arena, recording);
        // EEWorld::RecordStatistics (WSTA): only a game left runs it (EEWorld::Clear); its random draws and the
        // computers' topped-up totals reach nothing after it
        capture_only(recording, tag(b"WSTA"));
        stats_capture::ee_gamecpp_capture_statistics_sweep(shared);
        recording.exclusive(false);
        capture_only(recording, 0);
        recording.close();
    }
    if arg & 16 != 0 {
        missile_sweep(arena, token, recording);
        // the missiles it made stay on the map (the AI and UI threads would see them): nothing records after it
        recording.flush_combat();
        recording.close();
    }
    recording.flush_combat();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_the_cpp_packing() {
        // EE_COMBAT_TAG('C', 'B', 'S', 'L'): a | b << 8 | c << 16 | d << 24
        assert_eq!(tag(b"CBSL"), (b'C' as i64) | (b'B' as i64) << 8 | (b'S' as i64) << 16 | (b'L' as i64) << 24);
    }

    #[test]
    fn sight_snapshot_is_the_header_kind() {
        // kSightSnapshot was 19 in the deleted ee/EESightCapture.h
        assert_eq!(SIGHT_SNAPSHOT as u32, 19);
    }
}
