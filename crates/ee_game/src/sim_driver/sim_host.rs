//! TEST ONLY: EE-SIM's host reads and drives that were EESim.cpp's bodies (the C++ answers each call through
//! [`super::sim_ops`]): the UI's controls under the UI lock (the form on top, its class, a click, the lobby's combos,
//! the screens' lists, the control of a screen event), the physics' clock, the editor's presence, the idle human's
//! set-up, the save request, the platform switches, --flare and --volcano, the rules' overrides, the AI manifest's
//! ids, a unit class's value, and the simulation capture's sweeps (the five minutes' and the end's: the combat
//! formulas', the unit-list target search's, the missiles', EEMap's sight).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::gamecpp as gc;
use std::ffi::c_void;

use ee_base::math::types::GeTransformation;
use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};

use crate::screens::ui_ids::{EELoadGameControl, EESinglePlayerLoadGameControl};

use super::host::*;
use super::sim_ops::{h, hd, hf, ht, EeSimDriverSim as O, UiLock};

/// cbindgen:ignore
mod sys {
    pub(crate) use ee_sim::combat::capture_fold::game::ee_combat_capture_fold_flush;
    pub(crate) use ee_sim::netmsg::decisions::ee_netmsg_capture_decision_sweep;
    pub(crate) use ee_sim::units::pick_sweep::game::ee_units_fill_sweep;
    pub(crate) use ee_sim::units::pick_sweep::game::ee_units_select_pick_sweep;
}

use crate::gamecpp::{calamity_capture, cheats, msg_capture, stats_capture, tech_capture, weather};
use ee_sim::app::capture as cap;

/// `kSightSnapshot` (ee/EESightCapture.h): the minute's whole-map sight record.
const SIGHT_SNAPSHOT: u32 = 19;

/// `EESimCaptureRecord::Only(tag)` (0 clears it).
fn capture_only(tag: i64) {
    let tag = tag as u32;
    if tag != 0 {
        cap::ee_app_capture_only(&[tag]);
    } else {
        cap::ee_app_capture_only(&[]);
    }
}

/// `EECombatCaptureFlush`.
fn combat_flush() {
    sys::ee_combat_capture_fold_flush();
}

const TRIGGER_EVENT: i64 = 0x3f0; // kControlTriggerButtonUp
const FORM_LOBBY: u32 = 26;
const FORM_LOAD: u32 = 13;
const FORM_LOAD_SCENARIO: u32 = 4;
const FORM_CAMPAIGN_SELECT: u32 = 33;
const CAMPAIGN_SCENARIO_LIST: u32 = 2; // the campaign scenario select form's scenario list

fn form_id(form: usize) -> u32 {
    h(O::FormId, form, &[]) as u32
}

fn control_count(form: usize) -> u32 {
    h(O::FormControlCount, form, &[]) as u32
}

fn control(form: usize, k: u32) -> usize {
    h(O::FormControl, form, &[k as i64]) as usize
}

fn lines(list: usize) -> Vec<String> {
    (0..h(O::ListLineCount, list, &[])).map(|k| ht(O::ListData, list, k)).collect()
}

/// The form on top's id (0: none).
pub fn top_form() -> u32 {
    if !crate::gamecpp::globals::have!(gUIManager) {
        return 0;
    }
    let _lock = UiLock::hold();
    let form = gc::server_direct::current_form();
    if form != 0 {
        form_id(form) as u32
    } else {
        0
    }
}

/// The form on top's class name (a form shell: the class its kind replaces; a message box is EEUIFError).
pub fn top_form_class() -> String {
    let mut class = "none".to_string();
    if crate::gamecpp::globals::have!(gUIManager) {
        let _lock = UiLock::hold();
        let form = gc::server_direct::current_form();
        let shell = if form != 0 { h(O::FormShellOf, form, &[]) as usize } else { 0 };
        if shell != 0 {
            class = ht(O::ShellKindName, shell, 0);
        } else if form != 0 {
            class = ht(O::FormTypeName, form, 0);
        }
    }
    class
}

/// The control's trigger fired: 0, 1 the form is not on top or has no such control, 2 the control has no trigger.
pub fn click(form: u32, index: u32) -> i32 {
    let _lock = UiLock::hold();
    let top = gc::server_direct::current_form();
    if top == 0 || form_id(top) != form as u32 || index as u32 >= control_count(top) {
        return 1;
    }
    let c = control(top, index as u32);
    if c == 0 || h(O::ControlTriggerEvent, c, &[TRIGGER_EVENT]) == 0 {
        return 2;
    }
    h(O::ControlFire, c, &[TRIGGER_EVENT]);
    0
}

fn combo(form: usize, index: i32) -> usize {
    if form == 0 || index < 0 || index as u32 >= control_count(form) {
        return 0;
    }
    h(O::ComboOf, control(form, index as u32), &[]) as usize
}

/// The lobby combo's lines and selection; None when the control is not a combo on the lobby.
pub fn combo_lines(index: i32) -> Option<(Vec<String>, i32)> {
    let _lock = UiLock::hold();
    let form = gc::server_direct::current_form();
    if form == 0 || form_id(form) != FORM_LOBBY {
        return None;
    }
    let c = combo(form, index);
    let list = if c != 0 { h(O::ComboList, c, &[]) as usize } else { 0 };
    if list == 0 {
        return None;
    }
    let lines = lines(list);
    let mut selection: u32 = 0xffff_ffff;
    h(O::ComboSelection, c, &[&mut selection as *mut u32 as i64]);
    Some((lines, selection as u32 as i32 as i32))
}

/// The lobby combo's selection set; false when the lobby went away.
pub fn combo_select(index: i32, line: u32) -> bool {
    let _lock = UiLock::hold();
    let c = combo(gc::server_direct::current_form(), index);
    if c == 0 {
        return false;
    }
    h(O::ComboSetSelection, c, &[line as i64]);
    true
}

/// The load screen's, the play scenario screen's or the campaign scenario select form's file list (0: not on top).
fn screen_list(which: i32) -> usize {
    let form = gc::server_direct::current_form();
    let forms = [FORM_LOAD, FORM_LOAD_SCENARIO, FORM_CAMPAIGN_SELECT];
    let controls = [
        EESinglePlayerLoadGameControl::kSPLoadGameFileListBox as u32,
        EELoadGameControl::kLoadGameLoadFileListBox as u32,
        CAMPAIGN_SCENARIO_LIST,
    ];
    if form == 0 || !(0..=2).contains(&which) {
        return 0;
    }
    let w = which as usize;
    if form_id(form) != forms[w] || controls[w] >= control_count(form) {
        return 0;
    }
    // dynamic_cast<UILBString*> by the control's kind (a primary base: the same address)
    let c = control(form, controls[w]);
    if ee_ui::direct::control_is(c as *mut std::ffi::c_void, ee_ui::controlobj::EeUiControlKind::LBString) {
        c
    } else {
        0
    }
}

/// A screen's list's lines and selection (the campaign's list: the selection only when the list gives one; the file
/// lists: as it is written); None when it is not on top.
pub fn list_lines(which: i32) -> Option<(Vec<String>, u32)> {
    let _lock = UiLock::hold();
    let list = screen_list(which);
    if list == 0 {
        return None;
    }
    let mut selection: u32 = 0xffff_ffff;
    let ok = h(O::ListSelection, list, &[&mut selection as *mut u32 as i64]) == 0;
    let selection = if which == EE_SIM_DRIVER_LIST_CAMPAIGN && !ok { 0xffff_ffff } else { selection };
    Some((lines(list), selection))
}

/// A screen's list's selection changed (as its keys do); false when it is not on top.
pub fn list_select(which: i32, line: u32) -> bool {
    let _lock = UiLock::hold();
    let list = screen_list(which);
    if list == 0 {
        return false;
    }
    h(O::ListChangeSelection, list, &[line as i64, 1, 0]);
    true
}

/// The control of the form on top whose trigger is the screen event `code` (-1: none, or another form).
pub fn control_with_event(form: u32, code: u32) -> i32 {
    let _lock = UiLock::hold();
    let top = gc::server_direct::current_form();
    if top == 0 || form_id(top) != form as u32 {
        return -1;
    }
    for k in 0..control_count(top) {
        let c = control(top, k);
        let event = if c != 0 {
            h(O::ScreenEventOf, h(O::ControlTriggerEvent, c, &[TRIGGER_EVENT]) as usize, &[]) as usize
        } else {
            0
        };
        if event != 0 && h(O::ScreenEventCode, event, &[]) as u32 == code {
            return k as i32;
        }
    }
    -1
}

/// The physics' clock and state.
pub fn physics() -> EeSimDriverPhysics {
    let mut p = EeSimDriverPhysics { present: gc::globals::have!(gPhysics), ..Default::default() };
    if !p.present {
        return p;
    }
    p.timer_running = (crate::gamecpp::records::g_physics_rts().mTimerRunning as i64) != 0;
    p.game_over = (crate::gamecpp::records::g_physics_saved().mGameOver as i64) != 0;
    p.game_ms = (crate::gamecpp::records::g_physics_saved().mGameTime as i64) as i32;
    p.pt = physics_record().mNumTicksDone;
    p
}

/// The scenario editor on top with a map.
pub fn editor_up() -> bool {
    let _lock = UiLock::hold();
    let editor = h(O::EditorForm, 0, &[]);
    editor != 0 && gc::server_direct::current_form() as i64 == editor && !gc::records::g_rts().mMap.is_null()
}

/// The idle human as the harness's civilization pre-empt leaves it (ai_game.py: the civilization builder opened and
/// cancelled): the civilization timer sends its messages but opens no form, and the computers' civilizations are not
/// locked at its expiry. With `human_out`, allied both ways with every computer from the start: the computers'
/// attack choice prefers a human, and the classic's early raids went to this seat, which never fights back (the
/// computers stay at war with each other; an observer seat, or its units removed, ends the single-player game at
/// once).
pub fn prepare_human(human_out: bool) {
    let human = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let saved = ee_sim::world::player_fields::saved_of(human as u64);
    // SAFETY: the world's live current player, before the game runs
    unsafe {
        (*saved).mCivilizationChosen = true;
        (*saved).mCivilizationLocked = true;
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
    let text = gc::OwnedPtr::new(gc::str_new(), gc::str_free);
    crate::gamecpp::preferences::set_text(text.0, true, name.as_bytes());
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
        V::string(text.0),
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
    let ids: Vec<u32> = NAMES.iter().map(|n| ee_sim::ai::names_db::class_by_name(n.as_bytes()).max(0) as u32).collect();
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
    let physics = crate::gamecpp::globals::get!(gPhysics) as usize;
    *crate::gamecpp::records::at_head_mut(crate::physics::rec(physics) as usize, 0)
}

/// The complex unit's class category (`mUnitClass->mCategory`).
fn category_of(c: usize) -> i64 {
    // SAFETY: the live unit's record
    let class = crate::gamecpp::records::unit_class(c);
    crate::gamecpp::records::uc(class).mCategory as i64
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
        // SAFETY: a live unit of the world, on the simulation thread
        ee_sim::units::eu_body::game::ee_units_eu_body(
            ee_sim::units::eu_body::EE_UNITS_EU_DO_MOVE_TO,
            unit as *mut c_void,
            i64::from(mx),
            i64::from(my),
            1,
        );
    }
    2
}

/// --spawn: a unit of the data's `unit_type` for `player` at the tile (the class's CreateUnit, as a scenario
/// effect's create / upstream's `spawn` test command): the id, 0 when the type or the player is not there.
pub fn spawn_unit(player: u32, unit_type: &str, x: i32, y: i32) -> u32 {
    let class_id = ee_sim::ai::names_db::class_by_name(unit_type.as_bytes());
    if class_id < 0 || class_id >= h(O::ClassCount, 0, &[]) {
        return 0;
    }
    let class = crate::tech_tree::objects::class_at(class_id);
    if class == 0 {
        return 0;
    }
    // the editor's place: `CreateUnitAt` with the tile's transformation (the full class body: the map tile and
    // region chains, the id and the player), as EESEAPlaceUnit::Place's SEP_CREATE does
    let mut mat = GeTransformation::IDENTITY.m;
    mat[0][3] = x as f32;
    mat[1][3] = y as f32;
    let unit = ee_sim::units::uck_dispatch::game::create_unit_at(class as u64, 0, Some(mat), i64::from(player), 0);
    if unit == 0 {
        return 0;
    }
    // the seam's units are long-lived: a spawned pair fights at once and one is gone before the minute's look
    ee_sim::units::eu_body::game::ee_units_eu_body(
        ee_sim::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS,
        unit as *mut c_void,
        1_000_000,
        0,
        0,
    );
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
        ee_sim::units::player_lists::player_list(human as u64, ee_sim::units::player_lists::EE_UNITS_LISTS_ALLIES)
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
    let x = (crate::gamecpp::records::rts(spot).mTileX as i64) as i32 + 6;
    let y = (crate::gamecpp::records::rts(spot).mTileY as i64) as i32 + 6;
    let manager = gc::calamity_objects::calamity_manager();
    let cast =
        gc::calamity_objects::ee_gamecpp_calamity_create(manager as *mut c_void, 1, 9, 0xffff_ffff, 0, x, y, player);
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

/// The world's map and read-write lock (`gWorld.mMap`, `gWorld.mLock`; 0 and null before the world is made, and in a
/// unit test).
pub fn world_map_and_lock() -> (usize, *const ee_base::ts::EeTsLock) {
    #[cfg(not(test))]
    {
        use crate::rts::world::WorldCpp;
        let world = crate::gamecpp::global_objects::gWorld.as_mut_ptr() as usize;
        let r: &ee_sim::records::EeRtsWorldFields =
            crate::gamecpp::records::at_head_mut(ee_base::shim::ShimFfi.fields(world) as usize, 0);
        (r.mMap as usize, r.mLock as *const ee_base::ts::EeTsLock)
    }
    #[cfg(test)]
    (0, core::ptr::null())
}

/// `gWorld.mLock`'s `EE_SIM_DRIVER_*_LOCK` (was EESim.cpp's HostLock): the world's read-write lock, which the world's
/// constructor made.
pub fn world_lock(op: i32) {
    let lock = world_map_and_lock().1;
    if lock.is_null() {
        return;
    }
    let lock = crate::gamecpp::ts_lock(lock as usize);
    match op {
        EE_SIM_DRIVER_WRITE_LOCK => lock.write_lock(&ee_base::ts::PlatHost),
        EE_SIM_DRIVER_WRITE_UNLOCK => lock.write_unlock(&ee_base::ts::PlatHost),
        EE_SIM_DRIVER_READ_LOCK => lock.read_lock(&ee_base::ts::PlatHost),
        _ => lock.read_unlock(&ee_base::ts::PlatHost),
    }
}

/// --dump-load: the state dump of `path` at the loaded game's first tick, after the load's own fix-ups (was
/// EESim.cpp's HostDumpAfterLoad: `EEAfterLoad`).
pub fn dump_after_load(path: &str) {
    let path = path.to_string();
    crate::physics::after_load_rust(Box::new(move || super::dump::dump_state(&path)));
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
    use ee_sim::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_WONDERS};
    player_op(player, EE_UNITS_LISTS_WONDERS, ListOp::Len) as i32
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

fn capture_only_list(tags: &[i64]) {
    let list: Vec<u32> = tags.iter().map(|&t| t as u32).collect();
    cap::ee_app_capture_only(&list);
}

/// The combat formulas' sweep's host: EECanHeal, a unit's position, a class's projectile's acceleration.
fn combat_host(op: u32, a: u64, b: u64, out: &mut [f32; 3]) -> i32 {
    use super::combat_sweep::*;
    match op {
        EE_SIM_DRIVER_COMBAT_CAN_HEAL => {
            h(O::CanHeal, a as usize, &[b as i64]);
            0
        }
        EE_SIM_DRIVER_COMBAT_POSITION => {
            h(O::ComplexPosition, a as usize, &[out.as_mut_ptr() as i64]);
            0
        }
        EE_SIM_DRIVER_COMBAT_PROJECTILE => {
            let projectile = class_projectile(upgrade_class(a as usize));
            if projectile == 0 {
                return 0;
            }
            out[0] = hd(O::ClassAcceleration, projectile, &[], &[]);
            1
        }
        _ => 0,
    }
}

/// `EEGetRules()`'s Rust owner (`EERules::mRust`: the C++ mirror's values).
fn rules() -> std::sync::RwLockReadGuard<'static, ee_data::rules::Rules> {
    ee_data::ffi::game_rules()
}

/// An upgrade's class (`EEUnitClassUpgrade::mUnitClass`).
fn upgrade_class(upgrade: usize) -> usize {
    let p = crate::gamecpp::records::upgrade_ptr(upgrade);
    if p.is_null() {
        0
    } else {
        crate::gamecpp::records::at_head_mut::<ee_sim::world::UnitClassUpgrade>(p as usize, 0).class_handle() as usize
    }
}

/// A class's projectile class (`EEUnitClass::mProjectileClass`).
fn class_projectile(class: usize) -> usize {
    let p = crate::gamecpp::records::class_ptr(class);
    if p.is_null() {
        0
    } else {
        crate::gamecpp::records::at_head_mut::<ee_sim::world::unit_class::UnitClass>(p as usize, 0)
            .projectile_class_handle() as usize
    }
}

/// The combat formulas' sweep of the simulation capture (combat_sweep.rs, over the world views).
fn combat_capture_sweep() {
    let sweep = super::combat_sweep::EeSimDriverCombatSweep {
        tick_ms: physics_record().mTickTimeMs as i32,
        tick_seconds: physics_record().mTickSeconds,
        regeneration_interval: rules().combat.regeneration_interval,
        conversion_faith_cost: world(WORLD_CONVERSION_FAITH_COST).mLongValue,
        host: combat_host,
    };
    super::combat_sweep::ee_sim_driver_combat_sweep(&sweep);
}

/// A player's living, armed units on the map in its list order (`priests`: priests kept; `missiles`: missiles and
/// torpedoes kept).
fn armed_units(player: usize, priests: bool, missiles: bool) -> Vec<usize> {
    let (missile, torpedo) = (EEUnitCategory::kUnitCategoryMissile as i64, EEUnitCategory::kUnitCategoryTorpedo as i64);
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
            && (priests || h(O::ComplexIsPriest, c, &[]) == 0)
            && (missiles || ![missile, torpedo].contains(&category_of(c)))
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
fn list_search_sweep() {
    capture_only(tag(b"CBSL"));
    for p in 1..h(O::NumPlayers, 0, &[]) {
        let player = crate::tech_tree::objects::world_player(p);
        if player == 0 {
            continue;
        }
        let all = armed_units(player, false, true);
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
    capture_only(0);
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
fn missile_sweep() {
    capture_only_list(&[tag(b"CBMA"), tag(b"CBMH"), tag(b"CBGI"), tag(b"CBWI")]);
    cap::ee_app_capture_exclusive(true);
    let (missile, torpedo) = (EEUnitCategory::kUnitCategoryMissile as i64, EEUnitCategory::kUnitCategoryTorpedo as i64);
    let table: Vec<usize> =
        (0..h(O::ClassCount, 0, &[])).map(|k| crate::tech_tree::objects::class_at(k) as usize).collect();
    let mut classes = Vec::new();
    let mut launchers = Vec::new();
    for &class in &table {
        if class == 0 {
            continue;
        }
        let category = crate::gamecpp::records::uc(class).mCategory as i64;
        if category != missile && category != torpedo {
            continue;
        }
        let launcher = table.iter().copied().find(|&other| other != 0 && class_projectile(other) == class);
        classes.push(class);
        launchers.push(launcher.unwrap_or(0));
    }
    let mut armed: Vec<Vec<usize>> = Vec::new();
    for p in 1..h(O::NumPlayers, 0, &[]) {
        let all = armed_units(crate::tech_tree::objects::world_player(p), true, false);
        if !all.is_empty() {
            armed.push(all);
        }
    }
    let mut p = 0;
    while armed.len() > 1 && p < armed.len() {
        let target = *armed[(p + 1) % armed.len()].last().unwrap();
        let units = &armed[p];
        let first = units.len().saturating_sub(4);
        for (i, &a) in units.iter().enumerate().skip(first) {
            for (k, &class) in classes.iter().enumerate() {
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
                h(O::ComplexSetLocation, m, &[&start as *const GeTransformation as i64]);
                crate::gamecpp::gameops_direct::cx_set_launcher_class(
                    m,
                    &[if launchers[k] != 0 { launchers[k] } else { crate::gamecpp::records::unit_class(a) } as i64],
                    &[],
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
                let world = crate::gamecpp::global_objects::gWorld.as_mut_ptr();
                // SAFETY: the live world, under the world lock
                super::sed_host::ee_rts_world_flush_queued_placements(world as usize);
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
    cap::ee_app_capture_exclusive(false);
    capture_only(0);
}

/// TSGT, MAPS, MAPK: the app profile's end sweep of EEMap's sight and out-of-synch checksum (ee/EESightCapture.h).
pub fn sight_capture_sweep() {
    if !cap::ee_app_capture_active() || gc::records::g_rts().mMap.is_null() {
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
        crate::gamecpp::cheats::explore_unseen(last);
        h(O::MapFogSeen, last, &[]);
    }
    // two full cycles of the checksum's 64 x 64 windows
    let bands = (map_size + 63) / 64;
    let map = crate::gamecpp::map::world_map() as *mut c_void;
    for _ in 0..2 * bands * bands + 1 {
        crate::gamecpp::map::ee_gamecpp_map_checksum(map);
    }
}

/// A sweep or capture hook (`EE_SIM_DRIVER_SWEEP_*`).
pub fn sweep(kind: i32, arg: i32) {
    match kind {
        EE_SIM_DRIVER_SWEEP_FIVE_MINUTES => {
            // every five game minutes of a captured game
            // SAFETY: the simulation thread holds the world
            ee_sim::formations::units::capture_sweep();
            combat_capture_sweep();
            tech_capture::ee_gamecpp_tech_capture_sweep(); // the tech trees' sweep (ee/EETechCapture.h)
            calamity_capture::ee_gamecpp_capture_calamity_sweep(); // CanCastAt over every calamity class (ee/EETechCapture.h)
                                                                   // the Execute decisions' sweep (ee_sim netmsg decisions.rs): EEGetTradePrice's rates by resource
            let rates = [
                1.0f32,
                1.0,
                world(WORLD_TRADE_RATE_FOOD_WOOD).mFloatValue,
                world(WORLD_TRADE_RATE_FOOD_WOOD).mFloatValue2,
                world(WORLD_TRADE_RATE_STONE_IRON).mFloatValue,
                1.0,
                world(WORLD_TRADE_RATE_STONE_IRON).mFloatValue2,
            ];
            sys::ee_netmsg_capture_decision_sweep(&rates);
            sys::ee_units_select_pick_sweep(); // the box selection's pick over every player's units
            sys::ee_units_fill_sweep(); // the active groups' Fill test over every player's units
            h(O::GroupCommandSweep, 0, &[]); // the group commands' bodies over the dry host (ee/EEUnitHost.h)
        }
        EE_SIM_DRIVER_SWEEP_MESSAGES => {
            msg_capture::ee_gamecpp_msgcap_sweep(); // once (ee/EEMessageCapture.h)
        }
        EE_SIM_DRIVER_SWEEP_CALAMITIES => {
            calamity_capture::ee_gamecpp_capture_cast_calamities(arg); // --calamities
        }
        EE_SIM_DRIVER_SWEEP_UNITS => ee_sim::units::unit_sweep::ee_units_unit_sweep(arg as i64), // --unit-sweep
        EE_SIM_DRIVER_SWEEP_MINUTE => {
            // every game minute: the mini map's cells (MMSN; ee_game app world_capture.rs), the tile sight (TSGT)
            if crate::gamecpp::globals::have!(gMiniMap) {
                h(O::MiniMapSnapshot, 0, &[]);
            }
            crate::sight_capture::ee_app_sight_open_whole(SIGHT_SNAPSHOT, std::ptr::null());
            crate::sight_capture::ee_app_sight_close();
        }
        EE_SIM_DRIVER_SWEEP_CHEATS => {
            cheats::ee_gamecpp_capture_cheat_sweep(); // --app-sweep at five game minutes
        }
        EE_SIM_DRIVER_SWEEP_STORMS => {
            weather::ee_gamecpp_capture_storm_sweep(); // --app-sweep at ten
        }
        EE_SIM_DRIVER_SWEEP_END => end_sweep(arg),
        EE_SIM_DRIVER_SWEEP_HOLD => {
            cap::ee_app_capture_hold(arg != 0);
        }
        // --scenario: a shown dialog message ends now (ee/EEScenarioManager.h)
        EE_SIM_DRIVER_SWEEP_DIALOG if h(O::DialogShowing, 0, &[]) != 0 => {
            h(O::ShowDialogMessage, 0, &[]);
        }
        _ => {}
    }
}

/// The end of a game; `arg` 0: nothing swept, only the flush.
fn end_sweep(arg: i32) {
    if arg & 2 != 0 {
        // the 3D effects' sweep alone (the game's own records held since its start)
        cap::ee_app_capture_hold(false);
        // SAFETY: the game's effect manager (null: none)
        unsafe { ee_render::gfx::effect_sweep::ee_gfx_effects_sweep(crate::gamecpp::fx_world::current()) };
        combat_flush();
        cap::ee_app_capture_close();
        return;
    }
    if arg & 4 != 0 {
        // the active groups' sweep alone (the game's own records held since its start)
        cap::ee_app_capture_hold(false);
        ee_sim::units::ag_sweep::ee_units_ag_sweep();
        combat_flush();
        cap::ee_app_capture_close();
        return;
    }
    if arg & 1 != 0 {
        list_search_sweep();
    }
    if arg & 8 != 0 {
        // EEMap's sight and out-of-synch checksum (MAPS, MAPK; their TSGT): no game reaches them. The changed sight
        // would reach the other threads: nothing records after it
        combat_flush();
        capture_only_list(&[tag(b"MAPS"), tag(b"MAPK"), tag(b"TSGT")]);
        cap::ee_app_capture_exclusive(true);
        sight_capture_sweep();
        // EEWorld::RecordStatistics (WSTA): only a game left runs it (EEWorld::Clear); its random draws and the
        // computers' topped-up totals reach nothing after it
        capture_only(tag(b"WSTA"));
        stats_capture::ee_gamecpp_capture_statistics_sweep();
        cap::ee_app_capture_exclusive(false);
        capture_only(0);
        cap::ee_app_capture_close();
    }
    if arg & 16 != 0 {
        missile_sweep();
        // the missiles it made stay on the map (the AI and UI threads would see them): nothing records after it
        combat_flush();
        cap::ee_app_capture_close();
    }
    combat_flush();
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
        assert_eq!(SIGHT_SNAPSHOT, 19);
    }
}
