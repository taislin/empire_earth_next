//! TEST ONLY: the group command sweep (docs/RUST_PLAN.md R5b.4 leaf 4 (c); was C++, `EEGroupCommandSweep.cpp`;
//! the units' behaviour lane, round 2). No capture game sends a group command (EE-SIM's human idles; the computer
//! players send only walls), so the Rust bodies of the group commands (group.rs, commands.rs, rally.rs, ...) are run
//! here over the live world through the dry host (dry.rs: every world call logged, nothing changed), every five game
//! minutes, for every player and a set of selections and arguments. The USGC record holds the body's log, so the
//! capture's digest gates it like the others; a dry host mismatch stops EE-SIM (exit code 3).
//!
//! The cases are built from plain facts of the world ([`PlayerFacts`], [`WorldFacts`]: read through the world views
//! and the tech tree's views by [`GroupSweep`]) by [`player_cases`], in the C++ sweep's order and
//! with its field carry-over between cases (each case's record holds the fields its body reads).

use crate::app::capture::Divergence;
use crate::units::dry::DryHost;
use crate::units::host::HostRef;

/// The bodies (the record's first word).
pub const SWEEP_ATTACK_GROUND: u32 = 1;
pub const SWEEP_PATROL: u32 = 2;
pub const SWEEP_GATHER: u32 = 3;
pub const SWEEP_REPAIR: u32 = 4;
pub const SWEEP_ADD_PATROL_POINT: u32 = 5;
pub const SWEEP_ATTACK_UNIT: u32 = 6;
pub const SWEEP_HEAL_UNIT: u32 = 7;
pub const SWEEP_PATH_TO: u32 = 8;
pub const SWEEP_DROPOFF_RESOURCE: u32 = 9;
pub const SWEEP_BUILD_WALL: u32 = 10;
pub const SWEEP_UNLOAD_TRANSPORT: u32 = 11;
pub const SWEEP_BUILD_UNIT: u32 = 12;
pub const SWEEP_SMART_FARMERS: u32 = 13;
pub const SWEEP_CAST_CALAMITY: u32 = 14;
pub const SWEEP_SET_AIRPORT_COMMAND: u32 = 15;
pub const SWEEP_SET_RALLY_GOAL: u32 = 16;
pub const SWEEP_CLEAR_AIRPORT_COMMANDS: u32 = 17;
pub const SWEEP_STOP_ACTIVE_GROUP: u32 = 18;
pub const SWEEP_LOAD_GARRISON: u32 = 19;
pub const SWEEP_LOAD_TRANSPORT: u32 = 20;
pub const SWEEP_RESEARCH_TECHNOLOGY: u32 = 21;
pub const SWEEP_HACK_A_NEW_UNIT: u32 = 22;

/// The record's tag ("USGC").
pub const SWEEP_TAG: u32 = 0x4347_5355;

/// An id no unit has (the sweep's "no such unit" target).
pub const SWEEP_NO_UNIT: i32 = 0x7e00_0001;

const NONE: i32 = -1;
const UNIT_TYPE_FARM: u64 = 0x2a;
const UNIT_TYPE_GRANARY: u64 = 0x34;
const UNIT_TYPE_NAVY_YARD: u64 = 0x41;
const UNIT_TYPE_AIRPORT: u64 = 0x42;
const UNIT_TYPE_PATH_POINT: u64 = 0xdf;
const UNIT_TYPE_GRANARY_IMPROVED: u64 = 0x2ba;
/// Build Unit's technology no tree has a node of
const NO_TECHNOLOGY: i32 = 0x7e00;
/// Hack A New Unit's class past the table
const NO_CLASS: i32 = 0x7fff;

/// One case: the body and its arguments (`SweepCase`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SweepCase {
    pub body: u32,
    /// which selection (the record's)
    pub selection: u32,
    /// Attack Ground's, Add Patrol Point's, Path To's, ... point
    pub x: f32,
    pub y: f32,
    /// Patrol's, Gather's and Repair's target id (Hack A New Unit's player id)
    pub target: i32,
    pub queued: bool,
    /// Attack Unit's
    pub convert: bool,
    /// Path To's
    pub facing: f32,
    /// Path To's: 1 forced, 2 rotating, 4 queued, 8 group movement
    pub flags: u32,
    /// Build Wall's end
    pub end_x: f32,
    pub end_y: f32,
    /// Build Unit's, Cast Calamity's and Research Technology's (Hack A New Unit's class)
    pub technology: i32,
    /// Cast Calamity's caster; Set Rally Goal's building; Load Transport's passenger
    pub caster: i32,
    /// Set Airport Command's command
    pub command: i32,
}

/// A complex unit of the player's list (in its order), as the sweep reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OwnUnit {
    pub id: u32,
    /// its class's facts (None: the unit has no class)
    pub class: Option<OwnClass>,
    pub tile: (i64, i64),
    /// `GetPower()`
    pub power: i64,
    /// `mHitPoints < mStats->mMaxHitPoints`
    pub damaged: bool,
}

/// The class facts the sweep reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OwnClass {
    pub unit_type: u64,
    /// `IsLandBuilding()`
    pub land_building: bool,
    /// `mGarrisonCapacity > 0`
    pub garrison: bool,
    /// `IsTransport()`
    pub transport: bool,
}

/// One player's facts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerFacts {
    /// its index in the world's players (the record's)
    pub index: u32,
    pub id: u32,
    /// its list's complex units
    pub own: Vec<OwnUnit>,
    /// the next player's first complex unit
    pub next_first: Option<u32>,
    /// the technologies that make a granary, a house and a capitol (-1: none)
    pub build_techs: [i32; 3],
    /// the calamity technologies (one of each class kind, then Teleport)
    pub calamities: Vec<i32>,
    /// the first technology of each kind 0-9 and the first hero's
    pub research: Vec<i32>,
}

/// The world's facts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldFacts {
    /// the first unit of any list with resources left, and its class's type (None: no class)
    pub resource: Option<(u32, Option<u64>)>,
    /// the map's size (tiles per side)
    pub map_size: i64,
}

/// `(float)(long)v`
fn whole(v: f32) -> f32 {
    v as i32 as f32
}

/// The cases of one player, each handed to `run` with its selection's unit ids, in the C++ sweep's order.
/// `on_map(x, y)`: the map has a tile there.
pub fn player_cases(
    p: &PlayerFacts,
    w: &WorldFacts,
    on_map: impl Fn(i64, i64) -> bool,
    mut run: impl FnMut(&SweepCase, &[u32]) -> Result<(), Divergence>,
) -> Result<(), Divergence> {
    let own: Vec<u32> = p.own.iter().map(|u| u.id).collect();
    let tile_of = |id: u32| p.own.iter().find(|u| u.id == id).map(|u| u.tile);
    let path_point = p.own.iter().find(|u| u.class.is_some_and(|c| c.unit_type == UNIT_TYPE_PATH_POINT)).map(|u| u.id);
    let reversed: Vec<u32> = own.iter().rev().copied().collect();
    let from_point: Vec<u32> = match path_point {
        Some(pp) => std::iter::once(pp).chain(own.iter().copied()).collect(),
        None => Vec::new(),
    };
    let selections: [&[u32]; 4] = [&own, &reversed, &[], &from_point];
    // the targets: -1 (the nearest town's route), its first unit, the next player's first complex unit, its path
    // point, an id no unit has
    let mut targets = vec![NONE];
    targets.extend(own.first().map(|&i| i as i32));
    targets.extend(p.next_first.map(|i| i as i32));
    targets.extend(path_point.map(|i| i as i32));
    targets.push(SWEEP_NO_UNIT);
    let is_point = |t: i32| path_point.is_some_and(|pp| t == pp as i32);
    let resource = w.resource.map(|r| r.0 as i32);
    let mut gather_targets = Vec::new();
    gather_targets.extend(resource);
    gather_targets.extend(own.first().map(|&i| i as i32));
    gather_targets.push(SWEEP_NO_UNIT);
    let target2 = targets.get(2).copied();
    for (s, units) in selections.iter().enumerate() {
        let units: &[u32] = units;
        if s == 3 && units.is_empty() {
            continue;
        }
        let mut c = SweepCase { selection: s as u32, ..SweepCase::default() };
        // Attack Ground at the first unit's tile (else, or off the map: the map's centre) and at the map's centre
        c.body = SWEEP_ATTACK_GROUND;
        let first_tile = units.first().and_then(|&id| tile_of(id));
        let on = first_tile.is_some_and(|(x, y)| x >= 0 && y >= 0 && on_map(x, y));
        let center = (w.map_size / 2) as f32 + 0.5;
        let (fx, fy) = match first_tile {
            Some((x, y)) if on => (x as f32 + 0.5, y as f32 + 0.5),
            _ => (center, center),
        };
        c.x = fx;
        c.y = fy;
        run(&c, units)?;
        c.x = center;
        c.y = center;
        run(&c, units)?;
        // Add Patrol Point at the same two points
        c.body = SWEEP_ADD_PATROL_POINT;
        run(&c, units)?;
        c.x = fx;
        c.y = fy;
        run(&c, units)?;
        // Path To at the same two points, with no flag and with all four (facing 0.75)
        c.body = SWEEP_PATH_TO;
        for f in 0..2 {
            c.flags = if f == 1 { 0xf } else { 0 };
            c.facing = if f == 1 { 0.75 } else { 0.0 };
            c.x = fx;
            c.y = fy;
            run(&c, units)?;
            c.x = center;
            c.y = center;
            run(&c, units)?;
        }
        c.flags = 0;
        c.facing = 0.0;
        c.body = SWEEP_PATROL;
        c.x = 0.0;
        c.y = 0.0;
        for &t in &targets {
            c.target = t;
            run(&c, units)?;
        }
        // Gather, Repair and Attack Unit, each plain and queued
        for q in 0..2 {
            c.queued = q != 0;
            c.body = SWEEP_GATHER;
            for &t in &gather_targets {
                c.target = t;
                run(&c, units)?;
            }
            c.body = SWEEP_REPAIR;
            for &t in &targets[1..] {
                if is_point(t) {
                    continue;
                }
                c.target = t;
                run(&c, units)?;
            }
            c.body = SWEEP_ATTACK_UNIT;
            let mut attack: Vec<i32> = targets[1..].to_vec();
            attack.extend(resource);
            for (k, &t) in attack.iter().enumerate() {
                if is_point(t) {
                    continue;
                }
                c.target = t;
                for v in 0..(if k == 0 { 2 } else { 1 }) {
                    c.convert = v != 0;
                    run(&c, units)?;
                }
            }
            c.convert = false;
        }
        // Heal Unit: its own first unit, the next player's, no unit
        c.body = SWEEP_HEAL_UNIT;
        c.queued = false;
        for &t in &targets[1..] {
            if is_point(t) {
                continue;
            }
            c.target = t;
            run(&c, units)?;
        }
        // Dropoff Resource
        c.body = SWEEP_DROPOFF_RESOURCE;
        for &t in &targets[1..] {
            c.target = t;
            run(&c, units)?;
        }
        // Build Wall from the first point eight tiles east, and a one-tile wall at the centre
        c.body = SWEEP_BUILD_WALL;
        c.target = 0x2a;
        c.x = fx;
        c.y = fy;
        c.end_x = fx + 8.0;
        c.end_y = fy;
        run(&c, units)?;
        c.x = center;
        c.y = center;
        c.end_x = center;
        c.end_y = center;
        run(&c, units)?;
        c.end_x = 0.0;
        c.end_y = 0.0;
        // Unload Transport at the first point and at the centre
        c.body = SWEEP_UNLOAD_TRANSPORT;
        c.target = 0;
        c.x = whole(fx);
        c.y = whole(fy);
        run(&c, units)?;
        c.x = whole(center);
        c.y = whole(center);
        run(&c, units)?;
        // Build Unit: a granary, a house and a capitol and a technology with no node, plain and queued
        c.body = SWEEP_BUILD_UNIT;
        let build = [p.build_techs[0], p.build_techs[1], p.build_techs[2], NO_TECHNOLOGY];
        for (b, &tech) in build.iter().enumerate() {
            if tech == NONE {
                continue;
            }
            c.technology = tech;
            for q in 0..2 {
                c.queued = q != 0;
                c.x = whole(fx);
                c.y = whole(fy);
                run(&c, units)?;
                if b == 0 {
                    c.x = whole(center);
                    c.y = whole(center);
                    run(&c, units)?;
                }
            }
        }
        c.queued = false;
        // Smart Farmers at its own first unit, the next player's, its path point, no unit and its first granary
        c.body = SWEEP_SMART_FARMERS;
        c.x = 0.0;
        c.y = 0.0;
        let mut farm: Vec<i32> = targets[1..].to_vec();
        farm.extend(
            p.own
                .iter()
                .find(|u| {
                    u.class
                        .is_some_and(|c| c.unit_type == UNIT_TYPE_GRANARY || c.unit_type == UNIT_TYPE_GRANARY_IMPROVED)
                })
                .map(|u| u.id as i32),
        );
        for &t in &farm {
            c.target = t;
            run(&c, units)?;
        }
        // Cast Calamity: casters its first unit and its first unit with power; targets none and targets[2]
        c.body = SWEEP_CAST_CALAMITY;
        let mut casters: Vec<i32> = own.first().map(|&i| i as i32).into_iter().collect();
        casters.extend(p.own.iter().find(|u| u.power > 0).map(|u| u.id as i32));
        let cast_targets = [NONE, target2.unwrap_or(NONE)];
        c.x = whole(fx);
        c.y = whole(fy);
        for &caster in &casters {
            for &t in &cast_targets {
                for &k in &p.calamities {
                    c.caster = caster;
                    c.target = t;
                    c.technology = k;
                    run(&c, units)?;
                }
            }
        }
        c.caster = 0;
        c.technology = 0;
        // Set Airport Command: the commands of each queue kind and one with no queue, plain and queued
        c.body = SWEEP_SET_AIRPORT_COMMAND;
        c.x = fx;
        c.y = fy;
        let mut order = vec![NONE];
        order.extend(target2);
        order.extend(own.first().map(|&i| i as i32));
        order.push(SWEEP_NO_UNIT);
        for command in [8, 10, 13, 15, 20, 11] {
            for &t in &order {
                for q in 0..2 {
                    c.command = command;
                    c.target = t;
                    c.queued = q != 0;
                    run(&c, units)?;
                }
            }
        }
        c.command = 0;
        c.queued = false;
        // Set Rally Goal: from its first unit, first airport, navy yard and land building
        c.body = SWEEP_SET_RALLY_GOAL;
        let mut buildings: Vec<i32> = own.first().map(|&i| i as i32).into_iter().collect();
        let mut found = [NONE; 6]; // airport, navy yard, building, garrison, farm, damaged
        for u in &p.own {
            let Some(cl) = u.class else { continue };
            let id = u.id as i32;
            let tests = [
                cl.unit_type == UNIT_TYPE_AIRPORT,
                cl.unit_type == UNIT_TYPE_NAVY_YARD,
                cl.land_building,
                cl.garrison,
                cl.unit_type == UNIT_TYPE_FARM,
                cl.land_building && u.damaged,
            ];
            for (slot, hit) in found.iter_mut().zip(tests) {
                if *slot == NONE && hit {
                    *slot = id;
                }
            }
        }
        buildings.extend(found[..3].iter().copied().filter(|&f| f != NONE));
        let mut rally = vec![NONE];
        rally.extend(resource);
        rally.extend(target2);
        rally.extend(path_point.map(|i| i as i32));
        rally.extend(found[3..].iter().copied().filter(|&f| f != NONE));
        rally.push(SWEEP_NO_UNIT);
        for &b in &buildings {
            c.caster = b;
            for t in 0..=rally.len() {
                for q in 0..2 {
                    // the extra target: the building itself (the rally point cleared)
                    c.target = if t < rally.len() { rally[t] } else { b };
                    c.queued = q != 0;
                    run(&c, units)?;
                }
            }
        }
        c.caster = 0;
        c.queued = false;
        // Clear Airport Commands and Stop Active Group over the selection
        c.target = 0;
        c.x = 0.0;
        c.y = 0.0;
        c.body = SWEEP_CLEAR_AIRPORT_COMMANDS;
        run(&c, units)?;
        c.body = SWEEP_STOP_ACTIVE_GROUP;
        run(&c, units)?;
        // Load Garrison: into its first garrison, its first unit, targets[2] and an id no unit has
        let mut carriers: Vec<i32> = Vec::new();
        if found[3] != NONE {
            carriers.push(found[3]);
        }
        carriers.extend(own.first().map(|&i| i as i32));
        carriers.extend(target2);
        carriers.push(SWEEP_NO_UNIT);
        c.body = SWEEP_LOAD_GARRISON;
        for &t in &carriers {
            c.target = t;
            run(&c, units)?;
        }
        // Load Transport: onto its first transport and the carriers above
        if let Some(t) = p.own.iter().find(|u| u.class.is_some_and(|c| c.transport)) {
            carriers.insert(0, t.id as i32);
        }
        let passengers = [NONE, own.last().map_or(NONE, |&i| i as i32), SWEEP_NO_UNIT];
        c.body = SWEEP_LOAD_TRANSPORT;
        for &t in &carriers {
            for &k in &passengers {
                c.target = t;
                c.caster = k;
                run(&c, units)?;
            }
        }
        c.caster = 0;
        // Research Technology at its first unit, first land building, targets[2] and an id no unit has
        let mut at: Vec<i32> = own.first().map(|&i| i as i32).into_iter().collect();
        if found[2] != NONE {
            at.push(found[2]);
        }
        at.extend(target2);
        at.push(SWEEP_NO_UNIT);
        c.body = SWEEP_RESEARCH_TECHNOLOGY;
        for &b in &at {
            for &k in &p.research {
                for q in 0..2 {
                    c.target = b;
                    c.technology = k;
                    c.queued = q != 0;
                    run(&c, units)?;
                }
            }
        }
        c.technology = 0;
        c.queued = false;
        // Hack A New Unit: no class, its first unit's class, its first building's, the resource's and a class past
        // the table, at the first point, the centre, the corner and the far edge
        let mut classes = vec![NONE];
        if let Some(cl) = p.own.first().and_then(|u| u.class) {
            classes.push(cl.unit_type as i32);
        }
        if found[2] != NONE {
            if let Some(cl) = p.own.iter().find(|u| u.id as i32 == found[2]).and_then(|u| u.class) {
                classes.push(cl.unit_type as i32);
            }
        }
        if let Some((_, Some(t))) = w.resource {
            classes.push(t as i32);
        }
        classes.push(NO_CLASS);
        let edge = w.map_size as f32 - 0.5;
        let points = [(fx, fy), (center, center), (0.5, 0.5), (edge, edge)];
        c.body = SWEEP_HACK_A_NEW_UNIT;
        c.target = p.id as i32;
        for &k in &classes {
            for &(x, y) in &points {
                c.technology = k;
                c.x = x;
                c.y = y;
                run(&c, units)?;
            }
        }
    }
    Ok(())
}

/// The USGC record of a case after its body ran: the case's fields its body reads, the selection, the dry log and
/// its mismatches.
pub fn record(c: &SweepCase, player_index: u32, units: &[u32], log: &[u32], mismatches: u32) -> Vec<u8> {
    let mut r = Vec::new();
    let mut put = |v: u32| r.extend_from_slice(&v.to_le_bytes());
    put(c.body);
    put(player_index);
    put(c.selection);
    put(c.x.to_bits());
    put(c.y.to_bits());
    put(c.target as u32);
    let queued = if c.queued { 0x8000_0000 } else { 0 };
    match c.body {
        SWEEP_GATHER | SWEEP_REPAIR => put(u32::from(c.queued)),
        SWEEP_ATTACK_UNIT => put(u32::from(c.queued) | if c.convert { 2 } else { 0 }),
        SWEEP_PATH_TO => {
            put(c.flags);
            put(c.facing.to_bits());
        }
        SWEEP_BUILD_WALL => {
            put(c.end_x.to_bits());
            put(c.end_y.to_bits());
        }
        SWEEP_BUILD_UNIT | SWEEP_RESEARCH_TECHNOLOGY => put(c.technology as u32 | queued),
        SWEEP_CAST_CALAMITY => {
            put(c.technology as u32);
            put(c.caster as u32);
        }
        SWEEP_SET_AIRPORT_COMMAND => put(c.command as u32 | queued),
        SWEEP_SET_RALLY_GOAL => {
            put(c.caster as u32);
            put(u32::from(c.queued));
        }
        SWEEP_LOAD_TRANSPORT => put(c.caster as u32),
        SWEEP_HACK_A_NEW_UNIT => put(c.technology as u32),
        _ => {}
    }
    put(units.len() as u32);
    for &u in units {
        put(u);
    }
    put(log.len() as u32);
    for &w in log {
        put(w);
    }
    put(mismatches);
    r
}

/// Execute the same typed bodies as the live entry points, but require a case-owned dry host.
fn run_body(c: &SweepCase, player: HostRef, host: &mut DryHost<impl crate::units::dry::SweepReads>) {
    use crate::units::{boarding, commands, group, hack, rally, research};
    let selection = host.selection();
    let (x, y) = (c.x, c.y);
    match c.body {
        SWEEP_ATTACK_GROUND => group::attack_ground(host, player, selection, x, y),
        SWEEP_PATROL => group::patrol(host, player, selection, c.target),
        SWEEP_GATHER => group::gather(host, player, selection, c.target as u32, c.queued),
        SWEEP_ADD_PATROL_POINT => group::add_patrol_point(host, player, selection, x, y),
        SWEEP_ATTACK_UNIT => group::attack_unit(host, player, selection, c.target as u32, c.queued, c.convert),
        SWEEP_HEAL_UNIT => group::heal_unit(host, player, selection, c.target as u32),
        SWEEP_PATH_TO => {
            let options = group::PathToOptions {
                facing: c.facing,
                forced: c.flags & 1 != 0,
                rotating: c.flags & 2 != 0,
                queued: c.flags & 4 != 0,
                group_movement: c.flags & 8 != 0,
            };
            let _ = group::path_to(host, player, selection, x, y, options);
        }
        SWEEP_BUILD_WALL => group::build_wall(host, player, selection, c.target, (x, y), (c.end_x, c.end_y)),
        SWEEP_UNLOAD_TRANSPORT => group::unload_transport(host, player, selection, x as i64, y as i64),
        SWEEP_BUILD_UNIT => commands::build_unit(host, player, selection, c.technology, x as i64, y as i64, c.queued),
        SWEEP_SMART_FARMERS => commands::smart_farmers(host, player, selection, c.target as u32),
        SWEEP_CAST_CALAMITY => commands::cast_calamity(
            host,
            player,
            selection,
            c.caster as u32,
            c.target,
            x as i32,
            y as i32,
            c.technology,
        ),
        SWEEP_DROPOFF_RESOURCE => group::dropoff_resource(host, player, selection, c.target as u32),
        SWEEP_REPAIR => group::repair(host, player, selection, c.target as u32, c.queued),
        SWEEP_SET_AIRPORT_COMMAND => {
            rally::set_airport_command(host, player, selection, x, y, c.command, c.target, c.queued)
        }
        // the building owner's selection is the sweep's (the dry host's player_selection)
        SWEEP_SET_RALLY_GOAL => rally::set_rally_goal(host, player, c.caster as u32, x, y, c.target, c.queued),
        SWEEP_CLEAR_AIRPORT_COMMANDS => rally::clear_airport_commands(host, selection),
        SWEEP_STOP_ACTIVE_GROUP => rally::stop_active_group(host, selection),
        SWEEP_LOAD_GARRISON => boarding::load_garrison(host, player, selection, c.target as u32),
        SWEEP_LOAD_TRANSPORT => boarding::load_transport(host, player, selection, c.target as u32, c.caster),
        SWEEP_RESEARCH_TECHNOLOGY => {
            research::research_technology(host, player, selection, c.target as u32, c.technology, c.queued)
        }
        SWEEP_HACK_A_NEW_UNIT => {
            hack::hack_new_unit(host, player, c.technology, x, y, i64::from(c.target));
        }
        _ => {}
    }
}

use crate::world::view::{ClassView, PlayerView, UnitView, WorldView};

const AI_KIND_HERO: u64 = 0x1b;
const UNIT_TYPE_HOUSE: u64 = 0x25;
const UNIT_TYPE_CAPITOL: u64 = 0x29;
const TECH_TELEPORT: i64 = 1916;
const CALAMITY_GROUP_CAST: i32 = 0x12;

fn land_building(c: &ClassView<'_>) -> bool {
    let k = c.category();
    crate::units::cls_dispatch::is_land_building(k as usize)
}

/// `IsTransport()`: land, helicopter, naval and space transports and the fortress
fn transport(c: &ClassView<'_>) -> bool {
    matches!(c.category(), 0x10 | 0x11 | 0x12 | 0x21 | 0x1d)
}

fn own_unit(world: &crate::World, u: &UnitView<'_>) -> OwnUnit {
    let class = u.class_in(world).map(|c| OwnClass {
        unit_type: c.unit_type(),
        land_building: land_building(&c),
        garrison: c.unit_class().fields.mGarrisonCapacity > 0,
        transport: transport(&c),
    });
    OwnUnit {
        id: u.id(),
        class,
        tile: u.tile_xy(),
        power: u.power(),
        damaged: u.stats().is_some_and(|s| u.hit_points() < s.max_hit_points()),
    }
}

/// The tree's node ids, epoch by epoch, in the order of `GetNodeIDs`, with each node's data (None: no data).
fn nodes(world: &crate::World, p: &PlayerView<'_>) -> Vec<(i64, Option<crate::tech::nodes::EeTechNodeDataFields>)> {
    let mut out = Vec::new();
    let Some(tree) = p.player().objects.mTechnologies else { return out };
    let store = world.tech();
    for &epoch in store.tree_fields(tree).epochs() {
        let Some(lists) = store.lists(epoch) else { continue };
        for &id in lists.nodes.keys() {
            // GetNodeIDs followed by Get(id), even for a duplicate key in a different epoch.
            if let Some(node) = store.tree_get(tree, id) {
                out.push((id as i64, store.node_data(node).map(|d| d.fields)));
            }
        }
    }
    out
}

struct PlayerInput {
    handle: u64,
    facts: PlayerFacts,
    tiles: [Option<(i64, i64)>; 3],
    calamity_indices: Vec<(i32, u32)>,
    teleport: bool,
}

impl PlayerInput {
    fn read(world: &crate::World, w: WorldView<'_>, index: usize, n: usize) -> Option<Self> {
        let p = w.player(index)?;
        let own: Vec<_> = p.units_in(world).filter(|u| u.is_complex()).map(|u| own_unit(world, &u)).collect();
        let next_first =
            w.player((index + 1) % n).and_then(|q| q.units_in(world).find(|u| u.is_complex()).map(|u| u.id()));
        // Only the forward, reverse and path-point selections' lead units supply a tile.
        let tiles = [
            own.first(),
            own.last(),
            own.iter().find(|u| u.class.is_some_and(|c| c.unit_type == UNIT_TYPE_PATH_POINT)),
        ]
        .map(|unit| {
            let (x, y) = unit?.tile;
            w.map()?.tile(x, y).map(|_| (x, y))
        });
        let nodes = nodes(world, &p);
        let find = |unit_type: u64| {
            nodes
                .iter()
                .find(|(_, d)| d.is_some_and(|d| d.mUnitClass as i64 == unit_type as i64))
                .map_or(NONE, |(id, _)| *id as i32)
        };
        let build_techs = [find(UNIT_TYPE_GRANARY), find(UNIT_TYPE_HOUSE), find(UNIT_TYPE_CAPITOL)];
        let calamity_indices = nodes
            .iter()
            .filter_map(|(id, d)| {
                let index = d.as_ref()?.mCalamity;
                (index != 0 && *id != TECH_TELEPORT).then_some((*id as i32, index))
            })
            .collect();
        let teleport = p
            .player()
            .objects
            .mTechnologies
            .is_some_and(|tree| world.tech().tree_get(tree, TECH_TELEPORT as i32).is_some());
        // the first technology of each kind 0-9 and the first hero's
        let research = {
            let mut by_kind = [NONE; 11];
            for (id, d) in &nodes {
                let Some(d) = d else { continue };
                let (kind, class) = (d.mKind as i64, d.mUnitClass as i64);
                if (0..10).contains(&kind) && by_kind[kind as usize] == NONE {
                    by_kind[kind as usize] = *id as i32;
                }
                if by_kind[10] == NONE
                    && class > 0
                    && world.unit_classes().at(class as usize).is_some_and(|c| c.fields.mAIKind as u64 == AI_KIND_HERO)
                {
                    by_kind[10] = *id as i32;
                }
            }
            by_kind.into_iter().filter(|&k| k != NONE).collect()
        };
        Some(Self {
            facts: PlayerFacts {
                index: index as u32,
                id: p.id(),
                own,
                next_first,
                build_techs,
                calamities: Vec::new(),
                research,
            },
            handle: p.handle(),
            tiles,
            calamity_indices,
            teleport,
        })
    }

    fn resolve(&mut self, db: &crate::tech::calamity_record::Calamities) {
        use crate::tech::calamity_class::ClassKey;
        let mut slots = [NONE; 3];
        for &(tech, index) in &self.calamity_indices {
            let Some(class) = db.class(ClassKey::Index(index)).filter(|c| c.handle != 0) else { continue };
            let slot = if class.kind == CALAMITY_GROUP_CAST {
                0
            } else if class.cast_by_all {
                1
            } else {
                2
            };
            if slots[slot] == NONE {
                slots[slot] = tech;
            }
        }
        self.facts.calamities = slots.into_iter().filter(|&id| id != NONE).collect();
        if self.teleport {
            self.facts.calamities.push(TECH_TELEPORT as i32);
        }
    }
}

/// Snapshot the group command sweep together with the decision and selection sweeps.
pub(crate) struct GroupSweep {
    calamities: std::sync::Arc<crate::tech::calamity_record::Calamities>,
    facts: WorldFacts,
    players: Vec<PlayerInput>,
}

impl GroupSweep {
    pub(crate) fn read(world: &crate::World, view: WorldView<'_>) -> Self {
        let n = view.num_players() as usize;
        let resource = (0..n)
            .filter_map(|p| view.player(p))
            .find_map(|p| p.units_in(world).find(|u| u.is_unit() && u.resource_amount() > 0))
            .map(|u| (u.id(), u.class_in(world).map(|c| c.unit_type())));
        let map_size = view.map().map_or(0, |m| m.size());
        Self {
            calamities: world.shared.environment.calamities.clone(),
            facts: WorldFacts { resource, map_size },
            players: (0..n).filter_map(|i| PlayerInput::read(world, view, i, n)).collect(),
        }
    }

    /// Resolve the calamity database and issue cases only after the World borrow ends.
    pub(crate) fn visit(
        self,
        mut issue: impl FnMut(u64, u32, &SweepCase, &[u32]) -> Result<(), Divergence>,
    ) -> Result<(), Divergence> {
        for mut input in self.players {
            input.resolve(&self.calamities);
            let p = &input.facts;

            player_cases(
                p,
                &self.facts,
                |x, y| input.tiles.contains(&Some((x, y))),
                |c, units| issue(input.handle, p.index, c, units),
            )?;
        }
        Ok(())
    }

    #[cfg(not(test))]
    pub(crate) fn run(
        self,
        arena: &dyn crate::world::game_hooks::GameWorld,
        owner: &crate::app::capture::Recording,
    ) -> Result<(), Divergence> {
        use crate::units::host::GameHost;
        use std::ffi::c_void;
        self.visit(|player, index, c, units| {
            let player = player as *mut c_void;
            let mut host = DryHost::new(GameHost::for_sweep(arena), units);
            run_body(c, HostRef(player), &mut host);
            let (log, mismatches) = host.finish();
            owner.commit(SWEEP_TAG, &record(c, index, units, &log, mismatches));
            if mismatches != 0 {
                eprintln!(
                    "EE-GROUP-COMMAND: body {} player {} selection {} target {}: {} dry host mismatches",
                    c.body, index, c.selection, c.target, mismatches
                );
                return Err(Divergence::GroupCommand);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "group_sweep_tests.rs"]
mod tests;
