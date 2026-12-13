//! The rest of the per-unit Lua interface's bindings (lane A, round 2; EECPNextUnits.cpp before): the class and
//! tech tree queries (ai.class, ai.can_hurt, ai.wonders, ai.techs, ai.epoch, ai.improve_cost), the seat's tuning,
//! the commands over the player's own state (ai.improve, ai.gate, ai.tribute, ai.trade, ai.diplomacy,
//! ai.garrison_fill, ai.test_spawn), the view's safety tests and searches (ai.can_place, ai.enemy_near,
//! ai.site_blocked, ai.build_unsafe, ai.place), and the continent manager's and the path manager's (ai.area,
//! ai.area_point, ai.forest_point, ai.hill_point, ai.choke_point, ai.water_sites, ai.unexplored, ai.wall_line,
//! ai.wall_stretches, ai.wall_path, ai.wall_route, ai.wall_route_result).
//!
//! A child of `units_bind` (its helpers, its host, its rules: the same Lua calls in the same order, no destructor
//! across a Lua call, scratch in the state). The tech tree is read through `ee_sim::world`'s tech views; the node
//! methods with bodies (`GetIsAvailable`, `GetIsObsolete`, `GetCost`: the walks and the capture), the classic's
//! data (the personality, the cheats, the behaviour table) and the continent manager's objects are host ops.
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_int, CStr};

use super::*;
use crate::world::{NodeView, TechTreeView};

// ---------------------------------------------------------------------------------------------------------------
// The host's further operations (EECPNextUnits.cpp ee_ai_units_host)

/// The class `a`'s `FliesOver()`.
pub const EE_AI_UNITS_HOST_FLIES_OVER: i32 = 50;
/// The class `a`'s `GetPopulationCost()`.
pub const EE_AI_UNITS_HOST_POP_COST: i32 = 51;
/// `gDamageTable[a][b] != 0` (0 without a table).
pub const EE_AI_UNITS_HOST_DAMAGES: i32 = 52;
/// The player `a`'s `GetTeamIndex()`.
pub const EE_AI_UNITS_HOST_TEAM_INDEX: i32 = 53;
/// The player `a`'s `GetNumWonderUnits()`.
pub const EE_AI_UNITS_HOST_WONDER_COUNT: i32 = 54;
/// `player->ScaleCost(node a->GetCost(b, c, 1.0f))` (the node's virtual: the capture's record).
pub const EE_AI_UNITS_HOST_NODE_COST: i32 = 55;
/// `player->ScaleCost(a)`.
pub const EE_AI_UNITS_HOST_SCALE_COST: i32 = 56;
/// The node `a`'s `GetIsAvailable()` (virtual: the walk).
pub const EE_AI_UNITS_HOST_NODE_AVAILABLE: i32 = 57;
/// The node `a`'s `GetIsObsolete()` (virtual: the walk).
pub const EE_AI_UNITS_HOST_NODE_OBSOLETE: i32 = 58;
/// `EECPNextTechName(a)` into `out` (1024 bytes, NUL-terminated) -> its length.
pub const EE_AI_UNITS_HOST_TECH_NAME: i32 = 59;
/// `player->CanProduce(a, b, 1, c != 0, 3, NULL)` (the computer player's).
pub const EE_AI_UNITS_HOST_CAN_PRODUCE_AS: i32 = 60;
/// The node `a`'s researched event improves a citizen's gathering (the classic research manager's test).
pub const EE_AI_UNITS_HOST_CITIZEN_UPGRADE: i32 = 61;
/// `EEIsEpochID(a)`.
pub const EE_AI_UNITS_HOST_IS_EPOCH_ID: i32 = 62;
/// `EEEpochCount()`.
pub const EE_AI_UNITS_HOST_EPOCH_COUNT: i32 = 63;
/// The next level's cost of the class `a`'s improvement `b` (`EeAiUnitsImproveCost` into `out`) -> 1, or 0: no
/// node now or no such improvement.
pub const EE_AI_UNITS_HOST_IMPROVE_COST: i32 = 64;
/// `player->CanBuy(a, b, NULL)`.
pub const EE_AI_UNITS_HOST_CAN_BUY: i32 = 65;
/// `EECPGateClass(player)`.
pub const EE_AI_UNITS_HOST_GATE_CLASS: i32 = 66;
/// The class `a` is a gate class (`EEUnitClassOfKind<EE_CLASS_KIND_GATE>`).
pub const EE_AI_UNITS_HOST_IS_GATE_CLASS: i32 = 67;
/// The side (1..4) a gate fits on over the player's finished wall at the tile (a, b); 0: none.
pub const EE_AI_UNITS_HOST_GATE_SIDE: i32 = 68;
/// The tribute of `c` of the resource `b` to the player `a` (the moves and both ledgers).
pub const EE_AI_UNITS_HOST_TRIBUTE: i32 = 69;
/// `gWorld.SetDiplomaticStance(player, a, b)`.
pub const EE_AI_UNITS_HOST_STANCE: i32 = 70;
/// The own finished building `a`'s garrison raised by `b` (`AddGarrison`) -> whether done.
pub const EE_AI_UNITS_HOST_GARRISON_FILL: i32 = 71;
/// `EECPNextSiteBlocked(player, unit a, NULL)`.
pub const EE_AI_UNITS_HOST_SITE_BLOCKED: i32 = 72;
/// `EECPNextBuildUnsafe(player, a, b)`.
pub const EE_AI_UNITS_HOST_BUILD_UNSAFE: i32 = 73;
/// `EECPNextSiteThreat(player, a, b, false, NULL)`.
pub const EE_AI_UNITS_HOST_SITE_THREAT: i32 = 74;
/// The classic's enemy test through the fog (the influence regions round the tile (a, b)) -> the count.
pub const EE_AI_UNITS_HOST_ENEMY_NEAR_ALL: i32 = 75;
/// `EECPNextPlaceSearch` with `out` an `EeAiUnitsPlace` -> 1 found.
pub const EE_AI_UNITS_HOST_PLACE: i32 = 76;
/// `EECPEngineFillsGarrison(player)`.
pub const EE_AI_UNITS_HOST_FILLS_GARRISON: i32 = 77;
/// The seat's tuning beyond its record (`EeAiUnitsTuning` into `out`).
pub const EE_AI_UNITS_HOST_TUNING: i32 = 78;
/// `ai.say`'s line: `a` is the UTF-8 text; the game log, the AI's chat inbox and the UI (0 in the headless
/// simulation).
pub const EE_AI_UNITS_HOST_SAY: i32 = 79;
/// `a` is the player's new name (the UI's and the chat's).
pub const EE_AI_UNITS_HOST_NAME: i32 = 161;
/// The player's new colour: `a`, `b`, `c` are the red, green and blue halves' bits (0..1).
pub const EE_AI_UNITS_HOST_COLOR: i32 = 162;
/// `a` is the civilization name the game shows for the player (UTF-8).
pub const EE_AI_UNITS_HOST_CIV: i32 = 163;

/// `EE_AI_UNITS_HOST_IMPROVE_COST`'s answer.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsImproveCost {
    pub cost: [i32; 5],
    pub level: i32,
    pub max: i32,
}

/// `EE_AI_UNITS_HOST_PLACE`'s arguments and answer.
#[derive(Clone, Copy, Debug)]
pub struct EeAiUnitsPlace<'a> {
    pub unit_type: i32,
    pub mode: i32,
    pub x: i32,
    pub y: i32,
    pub first: i32,
    pub last: i32,
    /// the site's index (the script's, less one)
    pub site: i32,
    pub units: &'a [i32],
    pub out_x: i32,
    pub out_y: i32,
    pub out_gap: i32,
}

/// What `ai.tuning` reads beyond the computer player's record (`EE_AI_UNITS_HOST_TUNING`): the game's options,
/// the map, the continents, the manifest's switches, the cheats, the personality and the experiments, the
/// behaviour table's values.
#[derive(Clone, Copy, Debug)]
pub struct EeAiUnitsTuning {
    pub deathmatch: bool,
    pub all_managers: bool,
    pub epoch_start: i32,
    pub epoch_end: i32,
    pub space: bool,
    pub water_tiles: i32,
    pub land_tiles: i32,
    pub space_tiles: i32,
    pub largest_sea: i32,
    pub fills_garrison: bool,
    pub sees_all: bool,
    pub population_limit: i32,
    pub cheats: [bool; 7],
    /// the personality's id (NUL-terminated)
    pub id: [u8; 128],
    pub epoch_pressure_start: f32,
    pub epoch_pressure_full: f32,
    pub stone_span: f32,
    pub safe_bonus: f32,
    pub surplus: i32,
    pub surplus_cut: f32,
    pub low_stock: i32,
    pub floor: [f32; 5],
    pub max_citizen_share: f32,
    pub wood_slots: i32,
    pub moves_per_cycle: i32,
    pub demand_split: bool,
    pub coast_fishing: bool,
    pub forage_patches: bool,
    pub claim_range: bool,
    pub claim_needed: bool,
    pub early_town_centers: i32,
    pub early_trainers: i32,
    pub patch_expand: bool,
    pub standing_army: f32,
    pub army_floor: f32,
    pub militia: bool,
    pub militia_towers: bool,
    pub prehistoric_army: i32,
    pub prehistoric_peace: bool,
    pub stone_peace: bool,
    pub naval_flee: bool,
    pub epoch_advance_time_scale: f32,
    /// the carrier fighters to keep: easy, medium, hard; then in a deathmatch
    pub carrier_fighters: [i32; 6],
    pub population_cap_own_weight: f32,
    pub population_cap_other_weight: f32,
}

impl Default for EeAiUnitsTuning {
    fn default() -> Self {
        Self {
            deathmatch: false,
            all_managers: false,
            epoch_start: 0,
            epoch_end: 0,
            space: false,
            water_tiles: 0,
            land_tiles: 0,
            space_tiles: 0,
            largest_sea: 0,
            fills_garrison: false,
            sees_all: false,
            population_limit: 0,
            cheats: [false; 7],
            id: [0; 128],
            epoch_pressure_start: 0.0,
            epoch_pressure_full: 0.0,
            stone_span: 0.0,
            safe_bonus: 0.0,
            surplus: 0,
            surplus_cut: 0.0,
            low_stock: 0,
            floor: [0.0; 5],
            max_citizen_share: 0.0,
            wood_slots: 0,
            moves_per_cycle: 0,
            demand_split: false,
            coast_fishing: false,
            forage_patches: false,
            claim_range: false,
            claim_needed: false,
            early_town_centers: 0,
            early_trainers: 0,
            patch_expand: false,
            standing_army: 0.0,
            army_floor: 0.0,
            militia: false,
            militia_towers: false,
            prehistoric_army: 0,
            prehistoric_peace: false,
            stone_peace: false,
            naval_flee: false,
            epoch_advance_time_scale: 0.0,
            carrier_fighters: [0; 6],
            population_cap_own_weight: 0.0,
            population_cap_other_weight: 0.0,
        }
    }
}

pub const EE_AI_UNITS_MSG_IMPROVE: i32 = 27;
pub const EE_AI_UNITS_MSG_HACK_NEW_UNIT: i32 = 28;
pub const EE_AI_UNITS_MSG_BUILD_GATE: i32 = 29;
pub const EE_AI_UNITS_MSG_EXCHANGE: i32 = 30;

/// `EE_AI_UNITS_HOST_EXEC`'s modes beyond 0 (the selection) and 1 (as it is): 2 under the borrowed slot; 3 under
/// it when it names the player
const MODE_BORROWED: i32 = 2;
const MODE_BORROWED_CHECKED: i32 = 3;

const RESOURCE_NAMES: [&CStr; 5] = [c"food", c"wood", c"stone", c"gold", c"iron"];
const RESOURCE_GOLD: i32 = 5;
const TYPE_TOWN_CENTER_L: i32 = 0x23;
const TYPE_CITIZEN: i32 = 0x20;
const TYPE_CITIZEN_2: i32 = 0x1e0;
const CAT_PLANET_SPACESHIP: u64 = 0x22;
const FAMILY_MINES: u64 = 0x16;
const MOVE_AIR: u8 = 1;
const MOVE_SEA: u8 = 4;
const MOVE_SPACE: u8 = 8;
const BLOCKED: [&CStr; 6] = [c"", c"unexplored", c"enemy_near", c"danger", c"area", c"tower"];

fn exec(g: &Game<'_>, mode: i32, id: i32, values: &[V]) {
    let m = message(id, mode, values);
    case_ops::exec(g.me_ptr.as_ptr(), &m);
}

fn class_ok<'t>(g: &Game<'t>, t: i32) -> Option<ClassView<'t>> {
    class_at(g, t)
}

fn tree<'t>(g: &Game<'t>) -> Option<TechTreeView<'t>> {
    g.me.tech_tree()
}

fn node_cost(g: &Game<'_>, n: &NodeView<'_>, resource: i32, unit_type: i32) -> i32 {
    host(EE_AI_UNITS_HOST_NODE_COST, g.me_ptr, n.handle() as i64, resource as i64, unit_type as i64) as i32
}

fn scale_cost(g: &Game<'_>, v: i32) -> i32 {
    host(EE_AI_UNITS_HOST_SCALE_COST, g.me_ptr, v as i64, 0, 0) as i32
}

fn node_flag(g: &Game<'_>, op: i32, n: &NodeView<'_>) -> bool {
    host(op, g.me_ptr, n.handle() as i64, 0, 0) != 0
}

fn node_data(n: &NodeView<'_>) -> Option<crate::tech::nodes::EeTechNodeDataFields> {
    n.data()
}

fn data_costs(n: &NodeView<'_>) -> [i32; 7] {
    node_data(n).map_or([0; 7], |d| d.mCosts)
}

/// The name of a tech into a buffer (the binding pushes it before the buffer goes)
fn tech_name(id: i32, buf: &mut [u8; 1024]) -> &CStr {
    let name = crate::ai::names_db::tech_name(i64::from(id));
    let len = name.len().min(1023);
    buf[..len].copy_from_slice(&name[..len]);
    buf[len] = 0;
    CStr::from_bytes_until_nul(&buf[..=len]).unwrap_or(c"")
}

/// `EECPUnitsMilli`: a float as thousandths
fn milli(v: f32) -> i32 {
    um::lrintf(v * 1000.0) as i32
}

fn push_ints(l: LuaCtx<'_>, values: &[i32]) {
    for (k, v) in values.iter().enumerate() {
        l.push_integer(*v as i64);
        l.raw_seti(-2, k as i64 + 1);
    }
}

/// `EECPUnitsPushCost`: the node's cost as the player pays it (for the class), then its listed cost scaled
fn push_cost(l: LuaCtx<'_>, g: &Game<'_>, n: &NodeView<'_>, unit_type: i32) {
    l.create_table(0, 5);
    for (i, name) in RESOURCE_NAMES.iter().enumerate() {
        l.push_integer(node_cost(g, n, RESOURCE_FOOD as i32 + i as i32, unit_type) as i64);
        l.set_field(-2, name);
    }
    l.set_field(-2, c"cost");
    let costs = data_costs(n);
    l.create_table(0, 5);
    for (i, name) in RESOURCE_NAMES.iter().enumerate() {
        l.push_integer(scale_cost(g, costs[RESOURCE_FOOD as usize + i]) as i64);
        l.set_field(-2, name);
    }
    l.set_field(-2, c"data_cost");
}

// ---------------------------------------------------------------------------------------------------------------
// The class and tech tree queries

/// `ai.can_hurt(attacker_type, target_type)` -> whether the attacker's weapon hurts the target's family (the
/// damage table)
pub(super) fn lua_can_hurt(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let attacker = class_arg(l, 1);
    let target = class_arg(l, 2);
    let t = read_token();
    let mut hurts = false;
    if let Some(g) = Game::new(&t, me_ptr) {
        if let (Some(a), Some(b)) = (class_ok(&g, attacker), class_ok(&g, target)) {
            let ammo: i32 = a.unit_class().fields.mAmmoType;
            let family = b.family() as i32;
            let flare: bool = b.unit_class().fields.mIsFlare;
            hurts = ammo >= 0
                && family >= 0
                && !flare
                && host(EE_AI_UNITS_HOST_DAMAGES, me_ptr, family as i64, ammo as i64, 0) != 0;
        }
    }
    l.push_boolean(hurts);
    1
}

/// `ai.damage(attacker_type, target_type)` -> the hit factor (percent) the attacker's weapon does to the target's
/// family (the damage table's row x column; 0: nothing, or a flare). docs/AI_LUA_UNITS §2.2's promise; the tables are
/// combat.yaml's, which a human can read too.
pub(super) fn lua_damage(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let attacker = class_arg(l, 1);
    let target = class_arg(l, 2);
    let t = read_token();
    let mut pct = 0;
    if let Some(g) = Game::new(&t, me_ptr) {
        if let (Some(a), Some(b)) = (class_ok(&g, attacker), class_ok(&g, target)) {
            let ammo = a.unit_class().fields.mAmmoType;
            let family = b.family() as i32;
            let flare = b.unit_class().fields.mIsFlare;
            if ammo >= 0 && family >= 0 && !flare {
                let f = crate::combat::damage_table::ee_combat_damage_factor(family, ammo);
                pct = (f * 100.0).round() as i32;
            }
        }
    }
    l.push_integer(i64::from(pct));
    1
}

/// `ai.wonders()` -> {victory, to_win, players = {{player, team, count}}, list = {{id, player, team, type, built,
/// x, y}}}: the wonders; a wonder's tile only where the player has explored it (or "sees_all")
pub(super) fn lua_wonders(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let all = host(EE_AI_UNITS_HOST_SEES_ALL, me_ptr, 0, 0, 0) != 0;
    l.create_table(0, 4);
    set_bool(l, c"victory", g.world.victory_enabled());
    set_int(l, c"to_win", g.world.wonders_to_win() as i32);
    l.create_table(0, 0);
    l.create_table(0, 0);
    let mut count: i64 = 0;
    let mut listed: i64 = 0;
    for i in 1..g.world.num_players() as usize {
        let Some(p) = g.world.player(i) else { continue };
        let Some(tree) = p.tech_tree().filter(|_| !p.observer()) else { continue };
        let team = host(EE_AI_UNITS_HOST_TEAM_INDEX, me_ptr, p.handle() as i64, 0, 0) as i32;
        l.create_table(0, 3);
        set_int(l, c"player", p.id() as i32);
        set_int(l, c"team", team);
        set_int(l, c"count", host(EE_AI_UNITS_HOST_WONDER_COUNT, me_ptr, p.handle() as i64, 0, 0) as i32);
        count += 1;
        l.raw_seti(-3, count);
        for u in p.units() {
            let Some(c) = u.complex_unit() else { continue };
            let Some(class) = c.class() else { continue };
            if c.hit_points() <= 0 || host(EE_AI_UNITS_HOST_LAND_BUILDING, me_ptr, class.handle() as i64, 0, 0) == 0 {
                continue;
            }
            let Some(node) = tree.node(class.technology()) else { continue };
            let kind: i32 = node_data(&node).map_or(0, |d| d.mKind);
            if kind != 4 {
                continue;
            }
            charge(l, s, COST_ID);
            l.create_table(0, 7);
            set_int(l, c"id", c.id() as i32);
            set_int(l, c"player", p.id() as i32);
            set_int(l, c"team", team);
            set_type_str(l, s, c"type", class.unit_type() as i32);
            set_bool(l, c"built", c.is_built());
            if p.handle() == g.me.handle() || all || g.explored(&c) {
                let (x, y) = c.tile_xy();
                set_int(l, c"x", x as i32);
                set_int(l, c"y", y as i32);
            }
            listed += 1;
            l.raw_seti(-2, listed);
        }
    }
    l.set_field(-3, c"list");
    l.set_field(-2, c"players");
    1
}

/// `ai.class(type)` -> static data from the class and the player's improvements (what the unit's panel shows)
pub(super) fn lua_class(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_RECORD);
    let unit_type = class_arg(l, 1);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else {
        l.push_nil();
        return 1;
    };
    let Some(c) = class_ok(&g, unit_type) else {
        l.push_nil();
        return 1;
    };
    let f = &c.unit_class().fields;
    l.create_table(0, 16);
    set_type_str(l, s, c"type", unit_type);
    set_str(l, c"category", category_class(&c, false));
    set_int(l, c"family", c.family() as i32);
    set_int(l, c"tech", c.technology() as i32);
    {
        // the cost as the player pays it (0 for a class the player's tree has no node for)
        let node = tree(&g).and_then(|tr| tr.node(c.technology()));
        l.create_table(0, 0);
        for (i, name) in RESOURCE_NAMES.iter().enumerate() {
            let v = node.as_ref().map_or(0, |n| node_cost(&g, n, RESOURCE_FOOD as i32 + i as i32, TYPE_TOWN_CENTER_L));
            l.push_integer(v as i64);
            l.set_field(-2, name);
        }
        l.set_field(-2, c"cost");
        l.create_table(0, 0);
        for (i, name) in RESOURCE_NAMES.iter().enumerate() {
            let v = node.as_ref().map_or(0, |n| scale_cost(&g, data_costs(n)[RESOURCE_FOOD as usize + i]));
            l.push_integer(v as i64);
            l.set_field(-2, name);
        }
        l.set_field(-2, c"data_cost");
    }
    set_bool(l, c"building", is_building(&c));
    set_int(l, c"size", f.mTileSize);
    set_int(l, c"garrison", f.mGarrisonCapacity);
    set_int(l, c"transport", f.mTransportCapacity);
    set_bool(l, c"can_garrison", f.mCanGarrison);
    set_int(l, c"ai_kind", c.ai_kind() as i32);
    l.create_table(3, 0);
    let counters: [i32; 3] = [f.mCounterKind1 as i32, f.mCounterKind2 as i32, f.mCounterKind3 as i32];
    push_ints(l, &counters);
    l.set_field(-2, c"counters");
    set_bool(l, c"attack_unit", f.mIsAttackUnit);
    set_bool(l, c"defense_unit", f.mIsDefenseUnit);
    set_bool(l, c"medic", f.mIsMedic);
    let rate: f32 = f.mConversionRate;
    set_bool(l, c"converts", f.mHasCalamityPowers || rate != 0.0);
    set_bool(l, c"is_transport", host(EE_AI_UNITS_HOST_IS_TRANSPORT, me_ptr, c.handle() as i64, 0, 0) != 0);
    set_bool(l, c"planet_spaceship", c.category() == CAT_PLANET_SPACESHIP);
    set_bool(l, c"mine", c.family() == FAMILY_MINES);
    set_int(l, c"influence", f.mInfluence as i32);
    set_int(l, c"epoch", f.mEpoch as i32);
    set_int(l, c"pop", host(EE_AI_UNITS_HOST_POP_COST, me_ptr, c.handle() as i64, 0, 0) as i32);
    {
        let d: u8 = f.mDomains;
        let domain = if (d & MOVE_AIR) != 0 && host(EE_AI_UNITS_HOST_FLIES_OVER, me_ptr, c.handle() as i64, 0, 0) == 0 {
            c"air"
        } else if (d & MOVE_SEA) != 0 {
            c"sea"
        } else if (d & MOVE_SPACE) != 0 {
            c"space"
        } else {
            c"land"
        };
        set_str(l, c"domain", domain);
    }
    let upgrade = host(EE_AI_UNITS_HOST_UPGRADE, me_ptr, g.me.handle() as i64, unit_type as i64, 0) as u64;
    if let Some(u) = crate::ai::stats_view(&t, upgrade) {
        let uf = &u.upgrade().fields;
        set_int(l, c"hp", uf.mMaxHitPoints);
        set_int(l, c"attack", um::lrintf(uf.mAttack) as i32);
        set_int(l, c"range", centi(uf.mRange));
        set_int(l, c"sight", centi(uf.mLineOfSight));
        set_int(l, c"speed", centi(uf.mMaxVelocity));
        set_int(l, c"reload", uf.mReloadTime);
        // an aircraft's fuel (ms in the air; 0: no limit)
        set_int(l, c"flight_time", uf.mFlightTime);
        // the armour per damage class (shock, arrow, pierce, gun, laser, missile: the game's own stats) and the area
        // effect's radius (the damage of a shot is attack x the tables - armour; see docs/AI_LUA_UNITS.md)
        l.create_table(6, 0);
        for (i, a) in uf.mArmor.iter().enumerate() {
            l.push_number(f64::from(*a));
            l.raw_seti(-2, (i + 1) as i64);
        }
        l.set_field(-2, c"armor");
        set_int(l, c"area", centi(uf.mAreaEffect));
    }
    // the class's improvements as this player buys them (dbupgrade: level now, max, the step each level adds, the cost
    // factor the price scales by, and the improvement points a level costs - an armour 1, the rest 2, the engine's
    // `improve::cost`), research.lua's ranks 2 and 4
    let table = host(case_ops::EE_AI_UNITS_HOST_CLASS_IMPROVEMENTS, me_ptr, c.handle() as i64, 0, 0) as usize;
    if let Some(upg) = ee_data::tables::upgrade_by_addr(table) {
        l.create_table(16, 0);
        for i in 0..16 {
            let level = host(case_ops::EE_AI_UNITS_HOST_IMPROVE_LEVEL, me_ptr, unit_type as i64, i as i64, 0) as i32;
            l.create_table(0, 5);
            set_int(l, c"level", level);
            set_int(l, c"max", upg.mMaxLevel);
            l.push_number(f64::from(upg.mFactors[i as usize].mOffset));
            l.set_field(-2, c"step");
            l.push_number(f64::from(upg.mFactors[i as usize].mScale));
            l.set_field(-2, c"factor");
            set_int(l, c"points", if (2..=7).contains(&i) { 1 } else { 2 });
            l.raw_seti(-2, i as i64 + 1);
        }
        l.set_field(-2, c"improvements");
    }
    // the damage class the target's armour is picked by and the attack kind whose hit factor the table holds
    set_int(l, c"weapon", f.mWeapon);
    set_int(l, c"ammo", f.mAmmoType);
    set_int(l, c"min_range", centi(f.mMinRange));
    1
}

/// `ai.techs{epoch = n, id = tech, name = data id}` -> the player's tech tree nodes of epochs n..0 (default: the
/// current epoch) in the tree's order, or the one node
pub(super) fn lua_techs(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let t = read_token();
    let g = Game::new(&t, me_ptr);
    let Some((g, tr)) = g.and_then(|g| tree(&g).map(|tr| (g, tr))) else {
        l.create_table(0, 0);
        return 1;
    };
    let mut epoch = tr.current_epoch() as i32;
    let mut only: i32 = -1;
    opt_int(l, 1, c"epoch", &mut epoch);
    opt_int(l, 1, c"id", &mut only);
    let name = units_lua::opt_string(l, 1, c"name");
    if let Some(name) = name {
        only = crate::ai::names_db::tech_by_name(name.to_bytes()) as i32;
    }
    if name.is_some() && only < 0 {
        l.create_table(0, 0);
        return 1;
    }
    // the ids in the state's scratch (a raising charge must not drop a Rust vector)
    let mut ids = Vec::new();
    if only >= 0 {
        ids.push(only);
    } else {
        let last = tr.epochs() - 1;
        let mut i = (epoch as i64).min(last);
        while i >= 0 {
            tr.epoch_node_ids(i, &mut ids);
            i -= 1;
        }
    }
    let n_ids = s.with_mut(|st| {
        st.ids = ids;
        st.ids.len()
    });
    charge(l, s, COST_CALL + n_ids as i64 * COST_RECORD);
    l.create_table(n_ids as c_int, 0);
    let mut n: i64 = 0;
    let mut buf = [0u8; 1024];
    for k in 0..n_ids {
        let id = s.with(|st| st.ids[k]);
        let Some(node) = tr.node(id as i64) else { continue };
        let Some(d) = node_data(&node) else { continue };
        l.create_table(0, 18);
        let did: i32 = d.mID;
        set_int(l, c"id", did);
        set_str(l, c"name", tech_name(did, &mut buf));
        set_int(l, c"epoch", node.epoch() as i32);
        set_int(l, c"kind", d.mKind);
        let mut class: i32 = if d.mMakesUnit { d.mUnitClass as i32 } else { -1 };
        if class >= 0 && class_ok(&g, class).is_some() {
            set_type_str(l, s, c"makes", class);
        } else {
            class = -1;
        }
        set_bool(l, c"counts_toward_epoch", d.mCountsTowardEpoch);
        set_bool(l, c"researched", node.researched());
        set_bool(l, c"available", node_flag(&g, EE_AI_UNITS_HOST_NODE_AVAILABLE, &node));
        set_bool(l, c"obsolete", node_flag(&g, EE_AI_UNITS_HOST_NODE_OBSOLETE, &node));
        set_int(l, c"obsolete_epoch", node.obsolete_epoch() as i32);
        let producers = node.unit_classes_len();
        l.create_table(producers as c_int, 0);
        let mut plain = false;
        let mut np: i64 = 0;
        for i in 0..producers {
            let producer = node.unit_class(i) as i32;
            let Some(pc) = class_ok(&g, producer) else { continue };
            let pname = type_name_copy(s, producer);
            l.push_cstr(pname.as_cstr());
            np += 1;
            l.raw_seti(-2, np);
            if let Some(other) = tr.node(pc.technology()) {
                if other.data().is_some()
                    && host(EE_AI_UNITS_HOST_IS_EPOCH_ID, me_ptr, other.id(), 0, 0) == 0
                    && producer != TYPE_CITIZEN
                    && producer != TYPE_CITIZEN_2
                {
                    plain = true;
                }
            }
        }
        l.set_field(-2, c"producers");
        set_bool(l, c"plain_producer", plain);
        let first = if producers > 0 { node.unit_class(0) as i32 } else { TYPE_CITIZEN };
        push_cost(l, &g, &node, if class >= 0 { class } else { TYPE_CITIZEN });
        let produce =
            |afford: i64| host(EE_AI_UNITS_HOST_CAN_PRODUCE_AS, me_ptr, did as i64, first as i64, afford) != 0;
        set_bool(l, c"producible", produce(0));
        set_bool(l, c"affordable", produce(1));
        set_bool(l, c"citizen_upgrade", node_flag(&g, EE_AI_UNITS_HOST_CITIZEN_UPGRADE, &node));
        n += 1;
        l.raw_seti(-2, n);
    }
    1
}

/// `ai.epoch(n)` -> epoch n's node: id, name, required_sol, current_sol, cost, available, researched; nil off the
/// tree
pub(super) fn lua_epoch(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_RECORD);
    let t = read_token();
    let index: i64 = if is_int(l, 1) { l.to_integer(1) as i32 as i64 } else { -1 };
    let g = Game::new(&t, me_ptr);
    let found = g.as_ref().and_then(|g| {
        let tr = tree(g)?;
        if index < 0 || index >= tr.epochs() || index >= host(EE_AI_UNITS_HOST_EPOCH_COUNT, me_ptr, 0, 0, 0) {
            return None;
        }
        let e = tr.epoch(index)?;
        e.data()?;
        let node = tr.node(e.id())?;
        Some((e, node))
    });
    let (Some(g), Some((e, node))) = (g.as_ref(), found) else {
        l.push_nil();
        return 1;
    };
    let mut buf = [0u8; 1024];
    l.create_table(0, 8);
    set_int(l, c"id", node.id() as i32);
    set_str(l, c"name", tech_name(node.id() as i32, &mut buf));
    set_int(l, c"required_sol", e.required_sol() as i32);
    set_int(l, c"current_sol", e.current_sol() as i32);
    push_cost(l, g, &node, TYPE_TOWN_CENTER_L);
    set_bool(l, c"available", node_flag(g, EE_AI_UNITS_HOST_NODE_AVAILABLE, &node));
    set_bool(l, c"researched", node.researched());
    1
}

/// `ai.improve_cost(class, what)` -> {food=, wood=, stone=, gold=, iron=, level=, max=}: the next level's cost of a
/// class's improvement (what: "attack", "hit_points", "range", "speed" or its number), or nil
pub(super) fn lua_improve_cost(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let unit_type = class_arg(l, 1);
    let mut what: i32 = -1;
    if is_int(l, 2) {
        what = int_at(l, 2);
    } else if l.type_of(2) == LUA_TSTRING {
        what = l.to_cstr(2).map_or(-1, |name| units_lua::improvement_kind(name.to_bytes()));
    }
    let mut c = EeAiUnitsImproveCost::default();
    if unit_type < 0 || what < 0 || !case_ops::improve_cost(me_ptr.as_ptr(), unit_type, what, &mut c) {
        return 0;
    }
    l.create_table(0, 7);
    for (i, name) in RESOURCE_NAMES.iter().enumerate() {
        set_int(l, name, c.cost[i]);
    }
    set_int(l, c"level", c.level);
    set_int(l, c"max", c.max);
    1
}

/// `ai.tuning()` -> what the classic computer player reads from data for this seat (floats as thousandths, keys
/// ending in _k)
pub(super) fn lua_tuning(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL + 40 * COST_RECORD / 10);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let Some(cp) = g.me.player().computer().map(|c| &c.fields) else { return 0 };
    let mut tu = EeAiUnitsTuning::default();
    host_ops::tuning(me_ptr.as_ptr(), &mut tu);
    l.create_table(0, 16);
    set_int(l, c"difficulty", cp.mDifficulty as i32);
    set_bool(l, c"deathmatch", tu.deathmatch);
    set_bool(l, c"all_managers", tu.all_managers);
    set_int(l, c"epoch_start", tu.epoch_start);
    set_int(l, c"epoch_end", tu.epoch_end);
    let kind: u32 = g.world.map().map_or(0, |m| m.as_map().fields.mMapCharacteristics);
    set_bool(l, c"island", (kind & 0x1) != 0);
    set_bool(l, c"planets", (kind & 0x4) != 0);
    set_bool(l, c"waterless", (kind & 0x2) != 0);
    set_bool(l, c"space", tu.space);
    set_int(l, c"water_tiles", tu.water_tiles);
    set_int(l, c"land_tiles", tu.land_tiles);
    set_int(l, c"space_tiles", tu.space_tiles);
    set_int(l, c"largest_sea", tu.largest_sea);
    set_bool(l, c"fills_garrison", tu.fills_garrison);
    set_bool(l, c"sees_all", tu.sees_all);
    set_int(l, c"population_limit", tu.population_limit);
    l.create_table(0, 7);
    const CHEATS: [&CStr; 7] = [c"cost", c"reveal", c"epochs", c"extra", c"popband", c"catchup", c"retire"];
    for (k, name) in CHEATS.iter().enumerate() {
        set_bool(l, name, tu.cheats[k]);
    }
    l.set_field(-2, c"cheats");
    l.create_table(0, 32);
    set_str(l, c"id", CStr::from_bytes_until_nul(&tu.id).unwrap_or(c""));
    set_int(l, c"epoch_pressure_start_k", milli(tu.epoch_pressure_start));
    set_int(l, c"epoch_pressure_full_k", milli(tu.epoch_pressure_full));
    set_int(l, c"stone_span_k", milli(tu.stone_span));
    set_int(l, c"safe_bonus_k", milli(tu.safe_bonus));
    set_int(l, c"surplus", tu.surplus);
    set_int(l, c"surplus_cut_k", milli(tu.surplus_cut));
    set_int(l, c"low_stock", tu.low_stock);
    l.create_table(0, 5);
    for (k, name) in RESOURCE_NAMES.iter().enumerate() {
        set_int(l, name, milli(tu.floor[k]));
    }
    l.set_field(-2, c"floor_k");
    set_int(l, c"max_citizen_share_k", milli(tu.max_citizen_share));
    set_int(l, c"wood_slots", tu.wood_slots);
    set_int(l, c"moves_per_cycle", tu.moves_per_cycle);
    set_bool(l, c"demand_split", tu.demand_split);
    set_bool(l, c"coast_fishing", tu.coast_fishing);
    set_bool(l, c"forage_patches", tu.forage_patches);
    set_bool(l, c"claim_range", tu.claim_range);
    set_bool(l, c"claim_needed", tu.claim_needed);
    set_int(l, c"early_town_centers", tu.early_town_centers);
    set_int(l, c"early_trainers", tu.early_trainers);
    set_bool(l, c"patch_expand", tu.patch_expand);
    set_int(l, c"standing_army_k", milli(tu.standing_army));
    set_int(l, c"army_floor_k", milli(tu.army_floor));
    set_bool(l, c"militia", tu.militia);
    set_bool(l, c"militia_towers", tu.militia_towers);
    set_int(l, c"prehistoric_army", tu.prehistoric_army);
    set_bool(l, c"prehistoric_attacks", !tu.prehistoric_peace);
    set_bool(l, c"stone_attacks", !tu.stone_peace);
    set_bool(l, c"naval_flee", tu.naval_flee);
    l.set_field(-2, c"personality");
    // the behaviour record values (EEComputerPlayer::Init; a scenario's SetAIVariable may have changed them)
    l.create_table(0, 180);
    tuning_behavior(l, &g, cp);
    set_int(l, c"epoch_advance_time_scale_k", milli(tu.epoch_advance_time_scale));
    const FIGHTERS: [&CStr; 6] = [
        c"carrier_fighters_easy",
        c"carrier_fighters_medium",
        c"carrier_fighters_hard",
        c"carrier_fighters_dm_easy",
        c"carrier_fighters_dm_medium",
        c"carrier_fighters_dm_hard",
    ];
    for (k, name) in FIGHTERS.iter().enumerate() {
        set_int(l, name, tu.carrier_fighters[k]);
    }
    set_int(l, c"population_cap_own_weight_k", milli(tu.population_cap_own_weight));
    set_int(l, c"population_cap_other_weight_k", milli(tu.population_cap_other_weight));
    l.set_field(-2, c"behavior");
    1
}

/// The behaviour record's values (EEComputerPlayer::Init's copies, `EeCpFields`), in the C++'s order
fn tuning_behavior(l: LuaCtx<'_>, g: &Game<'_>, cp: &crate::cp::fields::EeCpFields) {
    set_int(l, c"assist_allies_delay_easy", cp.mAssistAlliesDelayEasy as i32);
    set_int(l, c"assist_allies_delay_medium", cp.mAssistAlliesDelayMedium as i32);
    set_int(l, c"assist_allies_delay_hard", cp.mAssistAlliesDelayHard as i32);
    set_int(l, c"naval_unit_weight_k", milli(cp.mNavalUnitWeight));
    set_int(l, c"air_unit_weight_k", milli(cp.mAirUnitWeight));
    set_int(l, c"max_flame_throwers", cp.mMaxFlameThrowers as i32);
    set_int(l, c"unit_cost_medium_k", milli(cp.mUnitCostMedium));
    set_int(l, c"carrier_max_per_group", cp.mCarrierMaxPerGroup as i32);
    set_int(l, c"carrier_pop_percentage_k", milli(cp.mCarrierPopPercentage));
    set_int(l, c"carrier_chance_k", milli(cp.mCarrierChance));
    set_int(l, c"num_air_explorers", cp.mNumAirExplorers as i32);
    set_int(l, c"computer_aggression_k", milli(cp.mComputerAggression));
    set_int(l, c"attack_enemy_chance", cp.mAttackEnemyChance as i32);
    set_int(l, c"attack_to_claim_resource_chance", cp.mAttackToClaimResourceChance as i32);
    set_int(l, c"attack_for_revenge_chance", cp.mAttackForRevengeChance as i32);
    set_int(l, c"attack_group_size_min", cp.mAttackGroupSizeMin as i32);
    set_int(l, c"attack_group_size_max", cp.mAttackGroupSizeMax as i32);
    set_int(l, c"attack_frequency_per_epoch_k", milli(cp.mAttackFrequencyPerEpoch));
    set_int(l, c"attack_frequency_modifier_easy", cp.mAttackFrequencyModifierEasy as i32);
    set_int(l, c"attack_frequency_modifier_hard", cp.mAttackFrequencyModifierHard as i32);
    set_int(l, c"attack_frequency_floor", cp.mAttackFrequencyFloor as i32);
    set_int(l, c"attack_frequency_ceiling", cp.mAttackFrequencyCeiling as i32);
    set_int(l, c"attack_frequency_min", cp.mAttackFrequencyMin as i32);
    set_int(l, c"attack_frequency_max", cp.mAttackFrequencyMax as i32);
    set_int(l, c"initial_attack_delay_per_epoch", cp.mInitialAttackDelayPerEpoch as i32);
    set_int(l, c"attack_delay_modifier_easy", cp.mAttackDelayModifierEasy as i32);
    set_int(l, c"attack_delay_modifier_hard", cp.mAttackDelayModifierHard as i32);
    set_int(l, c"attack_delay_floor", cp.mAttackDelayFloor as i32);
    set_int(l, c"attack_delay_ceiling", cp.mAttackDelayCeiling as i32);
    set_int(l, c"initial_attack_delay_min", cp.mInitialAttackDelayMin as i32);
    set_int(l, c"initial_attack_delay_max", cp.mInitialAttackDelayMax as i32);
    set_int(l, c"specialized_unit_percentage_k", milli(cp.mSpecializedUnitPercentage));
    set_int(l, c"attack_group_modifier_easy", cp.mAttackGroupModifierEasy as i32);
    set_int(l, c"attack_group_modifier_medium", cp.mAttackGroupModifierMedium as i32);
    set_int(l, c"attack_group_modifier_hard", cp.mAttackGroupModifierHard as i32);
    set_int(l, c"rps_selection_non_islands_k", milli(cp.mRPSSelectionNonIslands));
    set_int(l, c"rps_selection_islands_k", milli(cp.mRPSSelectionIslands));
    set_int(l, c"specialized_unit_chance_k", milli(cp.mSpecializedUnitChance));
    set_int(l, c"bonzai_attack_level", cp.mBonzaiAttackLevel as i32);
    set_int(l, c"dm_early_attack_time", cp.mDMEarlyAttackTime as i32);
    set_int(l, c"dm_early_attack_scale_k", milli(cp.mDMEarlyAttackScale));
    set_int(l, c"town_guard_percentage_k", milli(cp.mTownGuardPercentage));
    set_int(l, c"citizen_percentage_k", milli(cp.mCitizenPercentage));
    set_int(l, c"unit_cost_reduction_easy", cp.mUnitCostReductionEasy as i32);
    set_int(l, c"unit_cost_reduction_hard", cp.mUnitCostReductionHard as i32);
    set_int(l, c"defense_group_size_min", cp.mDefenseGroupSizeMin as i32);
    set_int(l, c"defense_group_size_max", cp.mDefenseGroupSizeMax as i32);
    set_int(l, c"epoch_frequency_min", cp.mEpochFrequencyMin as i32);
    set_int(l, c"epoch_frequency_max", cp.mEpochFrequencyMax as i32);
    set_int(l, c"epoch_catch_up_min", cp.mEpochCatchUpMin as i32);
    set_int(l, c"epoch_catch_up_max", cp.mEpochCatchUpMax as i32);
    set_int(l, c"epoch_catch_up_easy_k", milli(cp.mEpochCatchUpEasy));
    set_int(l, c"epoch_catch_up_hard_k", milli(cp.mEpochCatchUpHard));
    set_int(l, c"epoch_catch_up_deathmatch_k", milli(cp.mEpochCatchUpDeathmatch));
    set_int(l, c"epoch_frequency_modifier_easy", cp.mEpochFrequencyModifierEasy as i32);
    set_int(l, c"epoch_frequency_modifier_hard", cp.mEpochFrequencyModifierHard as i32);
    set_int(l, c"expansion_timer_easy", cp.mExpansionTimerEasy as i32);
    set_int(l, c"expansion_timer_medium", cp.mExpansionTimerMedium as i32);
    set_int(l, c"expansion_timer_hard", cp.mExpansionTimerHard as i32);
    set_int(l, c"guard_continent_percentage_k", milli(cp.mGuardContinentPercentage));
    set_int(l, c"guard_chokepoint_air_percentage_k", milli(cp.mGuardChokepointAirPercentage));
    set_int(l, c"guard_chokepoint_percentage_k", milli(cp.mGuardChokepointPercentage));
    set_int(l, c"guard_high_ground_percentage_k", milli(cp.mGuardHighGroundPercentage));
    set_int(l, c"guard_town_percentage_k", milli(cp.mGuardTownPercentage));
    set_int(l, c"guard_town_land_percentage_k", milli(cp.mGuardTownLandPercentage));
    set_int(l, c"guard_waterway_percentage_k", milli(cp.mGuardWaterwayPercentage));
    set_int(l, c"hero_max_per_group", cp.mHeroMaxPerGroup as i32);
    set_int(l, c"hero_pop_percentage_k", milli(cp.mHeroPopPercentage));
    set_int(l, c"hero_chance_k", milli(cp.mHeroChance));
    set_int(l, c"num_improved_unit_types", cp.mNumImprovedUnitTypes as i32);
    set_int(l, c"num_improved_attributes", cp.mNumImprovedAttributes as i32);
    set_int(l, c"replenish_delay_min", cp.mReplenishDelayMin as i32);
    set_int(l, c"replenish_delay_max", cp.mReplenishDelayMax as i32);
    set_int(l, c"num_land_explorers", cp.mNumLandExplorers as i32);
    set_int(l, c"num_sea_explorers", cp.mNumSeaExplorers as i32);
    set_int(l, c"num_choke_points_to_guard", cp.mNumChokePointsToGuard as i32);
    set_int(l, c"anti_air_max", cp.mAntiAirMax as i32);
    set_int(l, c"airport_max", cp.mAirportMax as i32);
    set_int(l, c"archery_range_max", cp.mArcheryRangeMax as i32);
    set_int(l, c"barracks_max", cp.mBarracksMax as i32);
    set_int(l, c"dock_max", cp.mDockMax as i32);
    set_int(l, c"granary_max", cp.mGranaryMax as i32);
    set_int(l, c"hospital_max", cp.mHospitalMax as i32);
    set_int(l, c"cyber_factory_max", cp.mCyberFactoryMax as i32);
    set_int(l, c"cyber_lab_max", cp.mCyberLabMax as i32);
    set_int(l, c"naval_yard_max", cp.mNavalYardMax as i32);
    set_int(l, c"university_max", cp.mUniversityMax as i32);
    set_int(l, c"siege_factory_max", cp.mSiegeFactoryMax as i32);
    set_int(l, c"space_dock_max", cp.mSpaceDockMax as i32);
    set_int(l, c"stable_max", cp.mStableMax as i32);
    set_int(l, c"tank_factory_max", cp.mTankFactoryMax as i32);
    set_int(l, c"temple_max", cp.mTempleMax as i32);
    set_int(l, c"tower_max", cp.mTowerMax as i32);
    set_int(l, c"defensive_unit_cap_k", milli(cp.mDefensiveUnitCap));
    set_int(l, c"siege_weapon_percentage_k", milli(cp.mSiegeWeaponPercentage));
    set_int(l, c"max_attack_response_range_k", milli(cp.mMaxAttackResponseRange));
    set_int(l, c"min_military_buildings_easy", cp.mMinMilitaryBuildingsEasy as i32);
    set_int(l, c"min_military_buildings_easy_dm", cp.mMinMilitaryBuildingsEasyDM as i32);
    set_int(l, c"min_military_buildings_medium", cp.mMinMilitaryBuildingsMedium as i32);
    set_int(l, c"min_military_buildings_medium_dm", cp.mMinMilitaryBuildingsMediumDM as i32);
    set_int(l, c"min_military_buildings_hard", cp.mMinMilitaryBuildingsHard as i32);
    set_int(l, c"min_military_buildings_hard_dm", cp.mMinMilitaryBuildingsHardDM as i32);
    set_int(l, c"military_pop_percentage_k", milli(cp.mMilitaryPopPercentage));
    set_int(l, c"aid_threat_threshold_k", milli(cp.mAidThreatThreshold));
    set_int(l, c"pop_limit_adjustment_easy", cp.mPopLimitAdjustmentEasy as i32);
    set_int(l, c"pop_limit_adjustment_medium", cp.mPopLimitAdjustmentMedium as i32);
    set_int(l, c"pop_limit_adjustment_hard", cp.mPopLimitAdjustmentHard as i32);
    set_int(l, c"priest_max_per_group", cp.mPriestMaxPerGroup as i32);
    set_int(l, c"priest_pop_percentage_k", milli(cp.mPriestPopPercentage));
    set_int(l, c"priest_chance_k", milli(cp.mPriestChance));
    set_int(l, c"prophet_max_per_group", cp.mProphetMaxPerGroup as i32);
    set_int(l, c"prophet_pop_percentage_k", milli(cp.mProphetPopPercentage));
    set_int(l, c"prophet_chance_k", milli(cp.mProphetChance));
    set_int(l, c"research_frequency", cp.mResearchFrequency as i32);
    set_int(l, c"research_frequency_modifier_easy", cp.mResearchFrequencyModifierEasy as i32);
    set_int(l, c"research_frequency_modifier_hard", cp.mResearchFrequencyModifierHard as i32);
    set_int(l, c"drop_off_distance", cp.mDropOffDistance as i32);
    set_int(l, c"extra_resources", cp.mExtraResources as i32);
    set_int(l, c"town_center_upgrade_timer", cp.mTownCenterUpgradeTimer as i32);
    set_int(l, c"capitol_upgrade_timer", cp.mCapitolUpgradeTimer as i32);
    set_int(l, c"max_enabled_managers", cp.mMaxEnabledManagers as i32);
    set_int(l, c"manager_attack_wait", cp.mManagerAttackWait as i32);
    set_int(l, c"manager_epoch_advance_wait", cp.mManagerEpochAdvanceWait as i32);
    set_int(l, c"enable_stock_production", cp.mEnableStockProduction as i32);
    set_int(l, c"enable_stock_resource", cp.mEnableStockResource as i32);
    set_int(l, c"enable_stock_civilization", cp.mEnableStockCivilization as i32);
    set_int(l, c"enable_stock_exploration", cp.mEnableStockExploration as i32);
    set_int(l, c"enable_stock_defense", cp.mEnableStockDefense as i32);
    set_int(l, c"enable_stock_build", cp.mEnableStockBuild as i32);
    set_int(l, c"enable_stock_5", cp.mLE80 as i32);
    set_int(l, c"enable_stock_research", cp.mEnableStockResearch as i32);
    set_int(l, c"enable_stock_combat", cp.mEnableStockCombat as i32);
    set_int(l, c"enable_interval_k", milli(cp.mEnableInterval));
    set_int(l, c"military_count_weight_k", milli(cp.mMilitaryCountWeight));
    set_int(l, c"worker_count_weight_k", milli(cp.mWorkerCountWeight));
    set_int(l, c"units_per_anti_air", cp.mUnitsPerAntiAirBuilding as i32);
    set_int(l, c"units_per_airport", cp.mUnitsPerAirport as i32);
    set_int(l, c"units_per_archery_range", cp.mUnitsPerArcheryRange as i32);
    set_int(l, c"units_per_barracks", cp.mUnitsPerBarracks as i32);
    set_int(l, c"units_per_dock", cp.mUnitsPerDock as i32);
    set_int(l, c"units_per_granary", cp.mUnitsPerGranary as i32);
    set_int(l, c"units_per_hospital", cp.mUnitsPerHospital as i32);
    set_int(l, c"units_per_cyber_factory", cp.mUnitsPerCyberFactory as i32);
    set_int(l, c"units_per_cyber_lab", cp.mUnitsPerCyberLab as i32);
    set_int(l, c"units_per_naval_yard", cp.mUnitsPerNavalYard as i32);
    set_int(l, c"units_per_university", cp.mUnitsPerUniversity as i32);
    set_int(l, c"units_per_siege_factory", cp.mUnitsPerSiegeFactory as i32);
    set_int(l, c"units_per_space_dock", cp.mUnitsPerSpaceDock as i32);
    set_int(l, c"units_per_stable", cp.mUnitsPerStable as i32);
    set_int(l, c"units_per_tank_factory", cp.mUnitsPerTankFactory as i32);
    set_int(l, c"units_per_temple", cp.mUnitsPerTemple as i32);
    set_int(l, c"units_per_tower", cp.mUnitsPerTower as i32);
    set_int(l, c"tower_spacing_k", milli(cp.mTowerSpacing));
    set_int(l, c"ships_to_maintain_dm_easy", cp.mShipsToMaintainDMEasy as i32);
    set_int(l, c"ships_to_maintain_dm_medium", cp.mShipsToMaintainDMMedium as i32);
    set_int(l, c"ships_to_maintain_dm_hard", cp.mShipsToMaintainDMHard as i32);
    set_int(l, c"ships_to_maintain_easy", cp.mShipsToMaintainEasy as i32);
    set_int(l, c"ships_to_maintain_medium", cp.mShipsToMaintainMedium as i32);
    set_int(l, c"ships_to_maintain_hard", cp.mShipsToMaintainHard as i32);
    set_int(l, c"ship_maintenance_timer", cp.mShipMaintenanceTimer as i32);
    set_int(l, c"defensive_unit_update_easy", cp.mDefensiveUnitUpdateEasy as i32);
    set_int(l, c"defensive_unit_update_medium", cp.mDefensiveUnitUpdateMedium as i32);
    set_int(l, c"defensive_unit_update_hard", cp.mDefensiveUnitUpdateHard as i32);
    set_int(l, c"dm_defensive_unit_update_easy", cp.mDMDefensiveUnitUpdateEasy as i32);
    set_int(l, c"dm_defensive_unit_update_medium", cp.mDMDefensiveUnitUpdateMedium as i32);
    set_int(l, c"dm_defensive_unit_update_hard", cp.mDMDefensiveUnitUpdateHard as i32);
    set_int(l, c"town_guard_update_easy", cp.mTownGuardUpdateEasy as i32);
    set_int(l, c"town_guard_update_medium", cp.mTownGuardUpdateMedium as i32);
    set_int(l, c"town_guard_update_hard", cp.mTownGuardUpdateHard as i32);
    set_int(l, c"dm_town_guard_update_easy", cp.mDMTownGuardUpdateEasy as i32);
    set_int(l, c"dm_town_guard_update_medium", cp.mDMTownGuardUpdateMedium as i32);
    set_int(l, c"dm_town_guard_update_hard", cp.mDMTownGuardUpdateHard as i32);
    set_int(l, c"island_expansion_timer_easy", cp.mIslandExpansionTimerEasy as i32);
    set_int(l, c"island_expansion_timer_medium", cp.mIslandExpansionTimerMedium as i32);
    set_int(l, c"island_expansion_timer_hard", cp.mIslandExpansionTimerHard as i32);
    set_int(l, c"dm_attack_frequency_modifier_easy_k", milli(cp.mDMAttackFrequencyModifierEasy));
    set_int(l, c"dm_attack_frequency_modifier_medium_k", milli(cp.mDMAttackFrequencyModifierMedium));
    set_int(l, c"dm_attack_frequency_modifier_hard_k", milli(cp.mDMAttackFrequencyModifierHard));
    set_int(l, c"dm_initial_attack_modifier_easy_k", milli(cp.mDMInitialAttackModifierEasy));
    set_int(l, c"dm_initial_attack_modifier_medium_k", milli(cp.mDMInitialAttackModifierMedium));
    set_int(l, c"dm_initial_attack_modifier_hard_k", milli(cp.mDMInitialAttackModifierHard));
    set_int(l, c"mining_limit", g.me.player().fields.mMiningLimit as i32);
}

// ---------------------------------------------------------------------------------------------------------------
// The AI's voice and identity (the Age of AI port): its chat lines and inbox, the language model transport, and the
// player's name, colour and civilization name

/// `ai.say(text)` -> whether the line went out: a chat line as this computer player (the game's log, the AI's inbox
/// and the chat log); false in the headless simulation
pub(super) fn lua_say(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let ok = l.type_of(1) == LUA_TSTRING
        && l.to_cstr(1).is_some_and(|text| host(EE_AI_UNITS_HOST_SAY, me_ptr, text.as_ptr() as i64, 0, 0) != 0);
    l.push_boolean(ok);
    1
}

/// `ai.chat()` -> the next in-game chat line since the last call: `text, player`, or nil
pub(super) fn lua_chat(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    match crate::ai::chat::poll() {
        Some((player, text)) => {
            l.push_bytes(&text);
            l.push_integer(player as i64);
            2
        }
        None => {
            l.push_nil();
            1
        }
    }
}

/// `ai.name(text)` -> whether the player's name was set (the UI's and the chat's)
pub(super) fn lua_name(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let ok = l.type_of(1) == LUA_TSTRING
        && l.to_cstr(1).is_some_and(|text| host(EE_AI_UNITS_HOST_NAME, me_ptr, text.as_ptr() as i64, 0, 0) != 0);
    l.push_boolean(ok);
    1
}

/// `ai.toggle(kind)`: the scenario's AI toggle `kind` on this seat (the trigger's Set AI Toggle; upstream
/// `player_ai_toggle`, which `scen_targets.c` and the modules reading it use): "active", "cheat", "attack", "defend",
/// "build", "explore", "ignore", "gather". An unknown kind answers true (the game's default: allowed).
pub(super) fn lua_toggle(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let f = crate::cp::fields::fields_of(me_ptr.0);
    let kind = l.to_bytes(1).unwrap_or_default();
    // SAFETY: the live computer player's record
    let on = unsafe {
        match kind {
            b"active" => (*f).mActive,
            b"cheat" => (*f).mIsCheating,
            b"attack" => (*f).mCanAttack,
            b"defend" => (*f).mCanDefend,
            b"build" => (*f).mCanBuild,
            b"explore" => (*f).mCanExplore,
            b"ignore" => (*f).mIgnoreOthers,
            b"gather" => (*f).mCanGather,
            _ => true,
        }
    };
    l.push_boolean(on);
    1
}

/// `ai.scen_targets()`: this seat's scenario military targets (the trigger's Modify AI Military Target, upstream
/// scen_targets.c) as a list of `{x =, y =, attack =}`; the attack targets a scenario asks for come first.
pub(super) fn lua_scen_targets(l: LuaCtx<'_>) -> i32 {
    let t = read_token();
    let Some(g) = Game::new(&t, me_of(l)) else {
        l.new_table();
        return 1;
    };
    let targets = crate::scenario::effect_ai::ai_targets(g.me.id() as u32);
    l.new_table();
    for (k, (x, y, attack)) in targets.iter().enumerate() {
        l.new_table();
        l.push_integer(*x as i64);
        l.set_field(-2, c"x");
        l.push_integer(*y as i64);
        l.set_field(-2, c"y");
        l.push_boolean(*attack);
        l.set_field(-2, c"attack");
        l.raw_seti(-2, k as i64 + 1);
    }
    1
}

/// `ai.color(r, g, b)` -> whether the player's colour was set (0..1, or 0..255 when any is above 1)
pub(super) fn lua_color(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let (mut r, mut g, mut b) = (l.to_number(1) as f32, l.to_number(2) as f32, l.to_number(3) as f32);
    if r > 1.0 || g > 1.0 || b > 1.0 {
        r /= 255.0;
        g /= 255.0;
        b /= 255.0;
    }
    let ok =
        host(EE_AI_UNITS_HOST_COLOR, me_ptr, i64::from(r.to_bits()), i64::from(g.to_bits()), i64::from(b.to_bits()))
            != 0;
    l.push_boolean(ok);
    1
}

/// `ai.civ(text)` -> whether the civilization name the game shows was set
pub(super) fn lua_civ(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let ok = l.type_of(1) == LUA_TSTRING
        && l.to_cstr(1).is_some_and(|text| host(EE_AI_UNITS_HOST_CIV, me_ptr, text.as_ptr() as i64, 0, 0) != 0);
    l.push_boolean(ok);
    1
}

/// A table field's text (`""` when absent or not a string), pushed and popped.
fn table_text(l: LuaCtx<'_>, table: i32, key: &CStr) -> String {
    l.get_field(table, key);
    let text = l.to_cstr(-1).map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    l.pop(1);
    text
}

/// Lua's type of a missing argument (`lua.h`'s `LUA_TNONE`).
const LUA_TNONE: i32 = -1;

/// `ai.llm()` / `ai.llm(seq)` -> this player's answer to that request or a later one (nil while none) and its
/// sequence; `ai.llm{url, api_key, model, timeout, enabled, think}` configures; `ai.llm(prompt[, system])` starts one
/// request and returns the sequence to poll with (nil when disabled or busy)
pub(super) fn lua_llm(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let t = read_token();
    let player = Game::new(&t, me_ptr).map_or(0, |g| g.me.id() as i32);
    let kind = l.type_of(1);
    if kind == LUA_TNONE || kind == LUA_TNIL || kind == LUA_TNUMBER {
        let since = if kind == LUA_TNUMBER { l.to_integer(1) as u64 } else { 0 };
        match crate::ai::llm::poll(player, since) {
            Some((answer, seq)) => {
                l.push_bytes(&answer);
                l.push_integer(seq as i64);
            }
            None => {
                l.push_nil();
                l.push_integer(crate::ai::llm::seq(player) as i64);
            }
        }
        return 2;
    }
    if kind == LUA_TTABLE {
        l.get_field(1, c"enabled");
        let enabled = l.to_boolean(-1);
        l.pop(1);
        let url = table_text(l, 1, c"url");
        let key = table_text(l, 1, c"api_key");
        let model = table_text(l, 1, c"model");
        l.get_field(1, c"timeout");
        let timeout = if matches!(l.type_of(-1), LUA_TNUMBER | LUA_TSTRING) { l.to_integer(-1) as i32 } else { 20 };
        l.pop(1);
        l.get_field(1, c"think");
        let think = l.to_boolean(-1);
        l.pop(1);
        l.get_field(1, c"max_tokens");
        let max_tokens = if matches!(l.type_of(-1), LUA_TNUMBER | LUA_TSTRING) { l.to_integer(-1) as i32 } else { 300 };
        l.pop(1);
        l.get_field(1, c"temperature");
        let temperature = if matches!(l.type_of(-1), LUA_TNUMBER | LUA_TSTRING) { l.to_integer(-1) as i32 } else { 80 };
        l.pop(1);
        let extra = table_text(l, 1, c"extra");
        crate::ai::llm::configure(&url, &key, &model, enabled, timeout, think, max_tokens, temperature, &extra);
        l.push_boolean(true);
        return 1;
    }
    if kind == LUA_TSTRING {
        let prompt = l.to_cstr(1).map_or(&[][..], |s| s.to_bytes());
        let system = l.to_cstr(2).map(|s| s.to_bytes());
        let seq = crate::ai::llm::request(player, system, prompt);
        if seq == 0 {
            l.push_nil();
        } else {
            l.push_integer(seq as i64);
        }
        return 1;
    }
    l.push_nil();
    1
}

// ---------------------------------------------------------------------------------------------------------------
// The commands over the player's own state

/// `ai.improve(unit, n)`: one level of improvement n for the unit's class
pub(super) fn lua_improve(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let id = if is_int(l, 1) { int_at(l, 1) } else { 0 };
    let unit = g.own(s, id);
    let Some(unit) = unit.filter(|_| is_int(l, 2) && (0..=15).contains(&l.to_integer(2))) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    let improvement = int_at(l, 2);
    let unit_type = unit.class().map_or(0, |c| c.unit_type()) as i64;
    if host(EE_AI_UNITS_HOST_CAN_BUY, me_ptr, unit_type, improvement as i64, 0) == 0 {
        return result(l, CANNOT_AFFORD, 0, 0);
    }
    exec(&g, MODE_BORROWED, EE_AI_UNITS_MSG_IMPROVE, &[V::I(unit.id() as i64), V::I(improvement as i64)]);
    result(l, OK, 1, 0)
}

/// `ai.gate(type, x, y)`: a gate of the class over the finished wall pieces at the tile, at once (EEBuildGate);
/// cannot_place where no wall of five finished pieces lies
pub(super) fn lua_gate(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let named = l.type_of(1) == LUA_TNIL || (l.type_of(1) == LUA_TSTRING && l.str_eq(1, c"gate"));
    let unit_type = if named && tree(&g).is_some() {
        host(EE_AI_UNITS_HOST_GATE_CLASS, me_ptr, 0, 0, 0) as i32
    } else {
        class_arg(l, 1)
    };
    let class =
        class_ok(&g, unit_type).filter(|c| host(EE_AI_UNITS_HOST_IS_GATE_CLASS, me_ptr, c.handle() as i64, 0, 0) != 0);
    let Some(class) = class.filter(|_| is_int(l, 2) && is_int(l, 3)) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let (x, y) = (int_at(l, 2), int_at(l, 3));
    if !g.world.map().is_some_and(|m| m.tile(x as i64, y as i64).is_some()) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let tech = class.technology();
    s.with_mut(|st| st.ids2.clear());
    if tree(&g).and_then(|tr| tr.node(tech)).is_none() {
        trace_cmd(&g, s, "gate", NOT_IN_EPOCH, 0, unit_type, 0);
        return result(l, NOT_IN_EPOCH, 0, 0);
    }
    let side = host(EE_AI_UNITS_HOST_GATE_SIDE, me_ptr, x as i64, y as i64, 0);
    if side == 0 {
        trace_cmd(&g, s, "gate", CANNOT_PLACE, 0, unit_type, x * 10000 + y);
        return result(l, CANNOT_PLACE, 0, 0);
    }
    let me_id = g.me.id() as i64;
    exec(&g, 1, EE_AI_UNITS_MSG_BUILD_GATE, &[V::P(x as f32, y as f32), V::I(tech), V::I(side), V::I(me_id)]);
    trace_cmd(&g, s, "gate", OK, 1, unit_type, x * 10000 + y);
    result(l, OK, 1, 0)
}

fn resource_of(g: &Game<'_>, k: i32) -> i32 {
    g.me.player().saved.mResourceCaps[k as usize]
}

/// The other player argument: in the game, not the player itself
fn other_player(l: LuaCtx<'_>, g: &Game<'_>) -> i32 {
    let other = if is_int(l, 1) { int_at(l, 1) } else { -1 };
    if other <= 0 || other as u64 >= g.world.num_players() {
        return -1;
    }
    match g.world.player(other as usize) {
        Some(p) if p.handle() != g.me.handle() => other,
        _ => -1,
    }
}

/// `ai.tribute(player, {food=, wood=, stone=, gold=, iron=})`: the resources given as a human's tribute
pub(super) fn lua_tribute(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    s.with_mut(|st| st.ids2.clear());
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let other = other_player(l, &g);
    if other < 0 || l.type_of(2) != LUA_TTABLE {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let mut amount = [0 as i32; 5];
    let mut total: i32 = 0;
    for k in 0..5 {
        amount[k] = units_lua::opt_amount(l, 2, RESOURCE_NAMES[k]);
        if amount[k] > resource_of(&g, RESOURCE_FOOD as i32 + k as i32) {
            trace_cmd(&g, s, "tribute", CANNOT_AFFORD, 0, other, amount[k]);
            return result(l, CANNOT_AFFORD, 0, 0);
        }
        total = total.wrapping_add(amount[k]);
    }
    if total <= 0 {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    for (k, &a) in amount.iter().enumerate() {
        if a > 0 {
            host(EE_AI_UNITS_HOST_TRIBUTE, me_ptr, other as i64, RESOURCE_FOOD as i64 + k as i64, a as i64);
        }
    }
    trace_cmd(&g, s, "tribute", OK, 1, other, total);
    result(l, OK, 1, 0)
}

/// `ai.request_help(player, n)`: ask another AI for up to `n` soldiers (the event `help_request`)
pub(super) fn lua_request_help(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let other = if is_int(l, 1) { int_at(l, 1) } else { -1 };
    if other <= 0 || other as u64 >= g.world.num_players() {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let n = if is_int(l, 2) { int_at(l, 2).clamp(1, 20) } else { 3 };
    let sender = g.me.id() as i32;
    let Some(receiver) = g.world.player(other as usize) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let cp = receiver.computer_player_handle();
    if cp == 0 || !crate::cp::objects::with_objects(cp, |o| !o.mNextState.is_null()) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    crate::ai::next_game::next_event_add(CpHandle(cp), crate::ai::names::EVENT_HELP_REQUEST as i32, sender, n as i32);
    result(l, OK, 1, 0)
}

/// `ai.trade(resource, "buy" or "sell", n)`: n lots of 100 bought with gold or sold for it (1 or 5 a call)
pub(super) fn lua_trade(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    s.with_mut(|st| st.ids2.clear());
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let mut resource: i32 = -1;
    if l.type_of(1) == LUA_TSTRING {
        resource = match l.to_cstr(1).map_or(&b""[..], CStr::to_bytes) {
            b"food" => 2,
            b"wood" => 3,
            b"stone" => 4,
            b"iron" => 6,
            _ => -1,
        };
    }
    let way: &[u8] = if l.type_of(2) == LUA_TSTRING { l.to_cstr(2).map_or(&b""[..], CStr::to_bytes) } else { b"" };
    let sell = way == b"sell";
    let n = if is_int(l, 3) { int_at(l, 3) } else { 1 };
    if resource < 0 || (!sell && way != b"buy") || (n != 1 && n != 5) {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let stock = if sell { resource_of(&g, resource) } else { resource_of(&g, RESOURCE_GOLD) };
    if stock <= 0 {
        trace_cmd(&g, s, "trade", CANNOT_AFFORD, 0, resource, n);
        return result(l, CANNOT_AFFORD, 0, 0);
    }
    exec(
        &g,
        MODE_BORROWED_CHECKED,
        EE_AI_UNITS_MSG_EXCHANGE,
        &[V::I(sell as i64), V::I(resource as i64), V::I((n == 5) as i64)],
    );
    trace_cmd(&g, s, "trade", OK, n, resource, sell as i32);
    result(l, OK, n, 0)
}

/// `ai.diplomacy(player, "ally" or "enemy")`: the stance towards another player
pub(super) fn lua_diplomacy(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    s.with_mut(|st| st.ids2.clear());
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return result(l, BAD_ARGUMENT, 0, 0) };
    let other = other_player(l, &g);
    let stance: &[u8] = if l.type_of(2) == LUA_TSTRING { l.to_cstr(2).map_or(&b""[..], CStr::to_bytes) } else { b"" };
    let ally = stance == b"ally";
    if other < 0 || (!ally && stance != b"enemy") {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let v = if ally { 0 } else { 1 };
    host(EE_AI_UNITS_HOST_STANCE, me_ptr, other as i64, v, 0);
    trace_cmd(&g, s, "diplomacy", OK, 1, other, v as i32);
    result(l, OK, 1, 0)
}

/// `ai.garrison_fill(id, n)` -> ok: an own finished building's garrison raised by n with no citizen going in (only
/// for an AI whose manifest entry declares "fills_garrison")
pub(super) fn lua_garrison_fill(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    if host(EE_AI_UNITS_HOST_FILLS_GARRISON, me_ptr, 0, 0, 0) == 0 || !is_int(l, 1) || !is_int(l, 2) {
        l.push_boolean(false);
        return 1;
    }
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else {
        l.push_boolean(false);
        return 1;
    };
    let raw_id = int_at(l, 1);
    let c = g.own(s, raw_id);
    let n = int_at(l, 2);
    let mut done = false;
    if let Some(c) = c {
        let capacity: i32 = c.class().map_or(0, |k| k.unit_class().fields.mGarrisonCapacity);
        if n > 0 && c.is_built() && c.hit_points() > 0 && capacity > 0 {
            done = host(EE_AI_UNITS_HOST_GARRISON_FILL, me_ptr, c.handle() as i64, n as i64, 0) != 0;
        }
    }
    trace(me_ptr, c"next.garrison_fill", &format!("id={} n={} done={}", int_at(l, 1), n, done as i32));
    l.push_boolean(done);
    1
}

/// TEST ONLY (EE_AI_TEST_SPAWN=1): `ai.test_spawn(type, x, y, player)` -> true: the cheat's unit (EEMHackANewUnit)
/// is made. Off: false
pub(super) fn lua_test_spawn(l: LuaCtx<'_>) -> i32 {
    let on = test_spawn_on();
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let unit_type = class_arg(l, 1);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else {
        l.push_boolean(false);
        return 1;
    };
    if !on
        || unit_type < 0
        || unit_type as usize >= ClassView::count(&t)
        || !is_int(l, 2)
        || !is_int(l, 3)
        || !tile_ok(&g, int_at(l, 2), int_at(l, 3))
    {
        l.push_boolean(false);
        return 1;
    }
    let player = if is_int(l, 4) { int_at(l, 4) } else { g.me.id() as i32 };
    if player < 0 || player as u64 >= g.world.num_players() {
        l.push_boolean(false);
        return 1;
    }
    let (x, y) = (int_at(l, 2), int_at(l, 3));
    exec(
        &g,
        MODE_BORROWED,
        EE_AI_UNITS_MSG_HACK_NEW_UNIT,
        &[V::I(unit_type as i64), V::P(x as f32, y as f32), V::I(player as u8 as i64)],
    );
    l.push_boolean(true);
    1
}

// ---------------------------------------------------------------------------------------------------------------
// The view's safety tests and the searches

/// `ai.can_place(type, x, y)` -> whether the class can be placed there now
pub(super) fn lua_can_place(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    let unit_type = class_arg(l, 1);
    if unit_type < 0 || !is_int(l, 2) || !is_int(l, 3) {
        l.push_boolean(false);
        return 1;
    }
    let ok = host(EE_AI_UNITS_HOST_CAN_PLACE, me_ptr, unit_type as i64, int_at(l, 2) as i64, int_at(l, 3) as i64);
    l.push_boolean(ok != 0);
    1
}

/// `ai.enemy_near(x, y)` -> whether armed enemy units stand near the tile: the seat's threat memory, or with
/// "sees_all" the classic's influence regions through the fog
pub(super) fn lua_enemy_near(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL + 20 * COST_SCAN);
    let has_map = {
        let t = read_token();
        WorldView::global(&t).is_some_and(|w| w.map().is_some())
    };
    if !is_int(l, 1) || !is_int(l, 2) || !has_map {
        l.push_boolean(false);
        return 1;
    }
    let (x, y) = (int_at(l, 1) as i64, int_at(l, 2) as i64);
    let near = if host(EE_AI_UNITS_HOST_SEES_ALL, me_ptr, 0, 0, 0) == 0 {
        host(EE_AI_UNITS_HOST_SITE_THREAT, me_ptr, x, y, 0) != 0
    } else {
        host(EE_AI_UNITS_HOST_ENEMY_NEAR_ALL, me_ptr, x, y, 0) > 0
    };
    l.push_boolean(near);
    1
}

/// `ai.site_blocked(resource)` -> nil when gatherers may go to the resource, else why not
pub(super) fn lua_site_blocked(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL + 400);
    let handle = if is_int(l, 1) { unit_handle(l.to_integer(1) as i32) } else { 0 };
    let usable = crate::ai::ai_world(|w| {
        crate::ai::unit_id_in(w, handle)
            .and_then(|id| w.units().get(id))
            .is_some_and(|u| u.rts.mIsValid && u.rts.mTile.is_some())
    });
    if !usable {
        l.push_cstr(c"unexplored");
        return 1;
    }
    let kind = host(EE_AI_UNITS_HOST_SITE_BLOCKED, me_ptr, handle as i64, 0, 0);
    if kind <= 0 || kind >= 6 {
        return 0;
    }
    l.push_cstr(BLOCKED[kind as usize]);
    1
}

/// `ai.build_unsafe(x, y)` -> nil when builders may go to the tile, else why not
pub(super) fn lua_build_unsafe(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL + 400);
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let kind = host(EE_AI_UNITS_HOST_BUILD_UNSAFE, me_ptr, int_at(l, 1) as i64, int_at(l, 2) as i64, 0);
    if kind <= 0 || kind >= 6 {
        return 0;
    }
    l.push_cstr(BLOCKED[kind as usize]);
    1
}

/// `ai.place(type, mode, {x =, y =, first =, last =, units = {ids}, site = index})` -> x, y, gap: a building site
/// by one of build()'s rules; nil: none
pub(super) fn lua_place(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    let unit_type = class_arg(l, 1);
    let mode: &[u8] = if l.type_of(2) == LUA_TSTRING { l.to_cstr(2).map_or(&b""[..], CStr::to_bytes) } else { b"" };
    const MODES: [&[u8]; 6] = [b"ring", b"tower", b"adjacent", b"centre", b"classic", b"dock"];
    let kind = MODES.iter().position(|m| *m == mode).map_or(-1, |k| k as i32);
    let (mut x, mut y, mut first, mut last, mut site): (i32, i32, i32, i32, i32) = (-1, -1, 0, 6, 0);
    opt_int(l, 3, c"x", &mut x);
    opt_int(l, 3, c"y", &mut y);
    opt_int(l, 3, c"first", &mut first);
    opt_int(l, 3, c"last", &mut last);
    opt_int(l, 3, c"site", &mut site);
    s.with_mut(|st| st.ids.clear());
    if l.type_of(3) == LUA_TTABLE {
        l.get_field(3, c"units");
        if l.type_of(-1) == LUA_TTABLE {
            let top = l.get_top();
            s.with_mut(|st| read_ids(l, top, &mut st.ids));
        }
        l.pop(1);
    }
    let first = first.max(0);
    let last = last.min(30);
    if kind < 0 || unit_type < 0 {
        charge(l, s, COST_CALL);
        return 0;
    }
    // classic, centre, dock: 30 rings
    let rings: i64 = if kind == 4 || kind == 3 || kind == 5 { 30 } else { last as i64 };
    let ids_len = s.with(|st| st.ids.len() as i64);
    charge(l, s, COST_CALL + (2 * rings + 1) * (2 * rings + 1) * 6 + ids_len * 50);
    let units = s.with(|st| st.ids.clone());
    let mut p = EeAiUnitsPlace {
        unit_type,
        mode: kind,
        x,
        y,
        first,
        last,
        site: site - 1,
        units: &units,
        out_x: 0,
        out_y: 0,
        out_gap: 0,
    };
    let Some((out_x, out_y, out_gap)) = world_ops::place(me_ptr, &mut p).then_some((p.out_x, p.out_y, p.out_gap))
    else {
        return 0;
    };
    l.push_integer(out_x as i64);
    l.push_integer(out_y as i64);
    l.push_integer(out_gap as i64);
    3
}

/// `ai.used()` -> the instructions and charges this call has used so far (ee_ai lua_host.rs)
pub(super) fn lua_used(l: LuaCtx<'_>) -> i32 {
    l.used_binding()
}

// ---------------------------------------------------------------------------------------------------------------
// The continent manager's areas and the walls (the classic's continents, forests, hills, choke points; the wall
// planner's utilities and the path manager's requests). The continent manager's objects are reached only through
// these host ops: lane C re-points them when the continents move.

/// `gContinentManager.GetContinentAt(a, b)` (an `EEAIContinent*`; 0: none).
pub const EE_AI_UNITS_HOST_AREA_AT: i32 = 80;
/// `GetContinentByID(a)` for `0 < a < mContinents.size()` (0: none).
pub const EE_AI_UNITS_HOST_AREA_BY_ID: i32 = 81;
/// The area `a`'s id, category and tile count (`EeAiUnitsArea` into `out`).
pub const EE_AI_UNITS_HOST_AREA_INFO: i32 = 82;
/// A random tile of the area `a` from a stream seeded `(unsigned long)b` (`EeAiUnitsArea`'s x, y) -> 1, or 0 for an
/// empty area.
pub const EE_AI_UNITS_HOST_AREA_POINT: i32 = 83;
/// A forest's, a hill's or a choke point's random point (`EeAiUnitsAreaPick` in and out).
pub const EE_AI_UNITS_HOST_AREA_PICK: i32 = 84;
/// The shore tiles of the largest water body next to the land mass at (a, b) into `out` (a `EeAiUnitsTiles`) ->
/// their count, -1 when the water body does not touch it.
pub const EE_AI_UNITS_HOST_WATER_SHORE: i32 = 85;
/// `EEGetWallLine(from, to)` into `out` (a `EeAiUnitsTiles`) -> the count.
pub const EE_AI_UNITS_HOST_WALL_LINE: i32 = 86;
/// The wall line `out` (a `EeAiUnitsTiles`) is blocked by a land building (IsPathBlocked).
pub const EE_AI_UNITS_HOST_WALL_BLOCKED: i32 = 87;
/// `gContinentManager.GetForestAt((a, b)) != NULL`.
pub const EE_AI_UNITS_HOST_FOREST_AT: i32 = 88;
/// `EEAreTilesLevel` of the five tiles `out` (a `EeAiUnitsTiles`).
pub const EE_AI_UNITS_HOST_TILES_LEVEL: i32 = 89;
// (90..93 were the wall path and the wall routes' request, state and take: Rust since the paths lane's round 2,
// wall_path_tiles and the route functions below over ee_sim::astar pm_entry.rs and request.rs)

/// The list the last op handed out (it did not fit) again into `out` (a `EeAiUnitsTiles`) -> its length: no list is
/// computed twice (the shore's GetTilesNextTo and FindPath are captured).
pub const EE_AI_UNITS_HOST_TILES_AGAIN: i32 = 94;

/// An area's facts (`EE_AI_UNITS_HOST_AREA_INFO`, `AREA_POINT`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsArea {
    pub id: i32,
    pub category: i32,
    pub tiles: i32,
    pub x: i32,
    pub y: i32,
}

/// `EE_AI_UNITS_HOST_AREA_PICK`: `kind` 0 the land's forests, 1 its hills (those whose hull holds (x, y) or comes
/// within r tiles), 2 its choke points (the `r` nearest when r is above 0); the (pick mod count)-th one's random
/// point
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsAreaPick {
    pub kind: i32,
    pub land: u64,
    pub x: i32,
    pub y: i32,
    pub r: i32,
    pub pick: i64,
    pub seed: i64,
    /// out: the land's ids looked at, the ones picked from, whether the picked one has tiles, its point
    pub total: i32,
    pub found: i32,
    pub ok: bool,
    pub px: i32,
    pub py: i32,
}

/// A tile list the host fills or reads; `from`, `to` the ends.
#[derive(Clone, Debug, Default)]
pub struct EeAiUnitsTiles {
    pub xy: Vec<(i32, i32)>,
    pub from: [i32; 2],
    pub to: [i32; 2],
}

fn area_at(x: i32, y: i32) -> u64 {
    host(EE_AI_UNITS_HOST_AREA_AT, CpHandle::NULL, x as i64, y as i64, 0) as u64
}

fn area_info(a: u64) -> EeAiUnitsArea {
    let mut r = EeAiUnitsArea::default();
    if let Some((id, category)) = crate::astar::objects::with_continent(a, |c| (c.id, c.category)) {
        r.id = id as i32;
        r.category = category as i32;
    }
    r.tiles = crate::astar::objects::with_area(a, |_, tiles| tiles.set.size()).unwrap_or(0);
    r
}

/// Fills `s.tiles` via `fill` with the list's ends -> the count it has (-1: none).
fn fill_tiles(s: StateRef, ends: [[i32; 2]; 2], fill: impl FnOnce(&mut EeAiUnitsTiles) -> i64) -> i64 {
    let mut t = s.with_mut(|st| {
        st.tiles.clear();
        EeAiUnitsTiles { xy: std::mem::take(&mut st.tiles), from: ends[0], to: ends[1] }
    });
    let n = fill(&mut t);
    if n < 0 {
        t.xy.clear();
    }
    s.with_mut(|st| st.tiles = t.xy);
    n
}

/// `{{x, y}, ...}` of `s.tiles` into the table on top
fn push_tiles(l: LuaCtx<'_>, s: StateRef) {
    let n = s.with(|st| st.tiles.len());
    for k in 0..n {
        let (x, y) = s.with(|st| st.tiles[k]);
        l.create_table(2, 0);
        l.push_integer(x as i64);
        l.raw_seti(-2, 1);
        l.push_integer(y as i64);
        l.raw_seti(-2, 2);
        l.raw_seti(-2, k as i64 + 1);
    }
}

fn in_map(x: i32, y: i32) -> bool {
    let (w, h) = map_size();
    x >= 0 && y >= 0 && x < w && y < h
}

fn has_map() -> bool {
    let t = read_token();
    WorldView::global(&t).is_some_and(|w| w.map().is_some())
}

/// `ai.water_sites(x, y, {max = 64})` -> {{x, y}, ...}: the water tiles by the shore for docks, nearest first: the
/// largest water body's shore next to the land mass at (x, y) and the tiles round it, explored ones only
pub(super) fn lua_water_sites(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    l.create_table(0, 0);
    if !is_int(l, 1) || !is_int(l, 2) || !has_map() {
        return 1;
    }
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let mut max: i32 = 64;
    opt_int(l, 3, c"max", &mut max);
    let max = max.clamp(1, 512);
    charge(l, s, COST_CALL);
    let ends = [[x, y], [0, 0]];
    let shore = fill_tiles(s, ends, host_ops::water_shore);
    if shore < 0 {
        return 1;
    }
    charge(l, s, shore * 9 * COST_SCAN);
    // the shore tiles and the tiles round them, once each (their order goes: the sites are sorted below)
    s.with_mut(|st| {
        let n = st.tiles.len();
        for k in 0..n {
            let (sx, sy) = st.tiles[k];
            for dy in -1..=1 {
                for dx in -1..=1 {
                    st.tiles.push((sx + dx, sy + dy));
                }
            }
        }
        st.tiles.drain(..n);
        st.tiles.sort();
        st.tiles.dedup();
        st.sites.clear();
    });
    let (w, h) = map_size();
    {
        let t = read_token();
        let Some(g) = Game::new(&t, me_ptr) else { return 1 };
        let Some(map) = g.world.map() else { return 1 };
        let tiles = s.with(|st| st.tiles.clone());
        let mut sites = Vec::new();
        for &(tx, ty) in &tiles {
            if tx < 0 || ty < 0 || tx >= w || ty >= h {
                continue;
            }
            let Some(tile) = map.tile(tx as i64, ty as i64) else { continue };
            // explored, deep or shallow water
            if !g.tile_explored(&tile) || !matches!(tile.terrain_type(), 1 | 10) {
                continue;
            }
            sites.push((d2(tx, ty, x, y), ty, tx));
        }
        sites.sort(); // the distance, then the tile: the same order on every machine
        s.with_mut(|st| st.sites = sites);
    }
    let mut pushed: i32 = 0;
    let count = s.with(|st| st.sites.len());
    for k in 0..count {
        if pushed >= max {
            break;
        }
        let (_, ty, tx) = s.with(|st| st.sites[k]);
        l.create_table(2, 0);
        l.push_integer(tx as i64);
        l.raw_seti(-2, 1);
        l.push_integer(ty as i64);
        l.raw_seti(-2, 2);
        pushed += 1;
        l.raw_seti(-2, pushed as i64);
    }
    charge(l, s, pushed as i64 * COST_FIELD * 3);
    1
}

/// `ai.area(id)` or `ai.area(x, y)` -> {id, category = 1 land / 2 water / 3 cliff / 4 space / 5 map edge, tiles}; nil
/// for none
pub(super) fn lua_area(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let mut area = 0u64;
    if is_int(l, 1) && is_int(l, 2) {
        let (x, y) = (int_at(l, 1), int_at(l, 2));
        if in_map(x, y) {
            area = area_at(x, y);
        }
    } else if is_int(l, 1) {
        let id = l.to_integer(1);
        if id > 0 {
            area = host(EE_AI_UNITS_HOST_AREA_BY_ID, CpHandle::NULL, id, 0, 0) as u64;
        }
    }
    if area == 0 {
        return 0;
    }
    let a = area_info(area);
    l.create_table(0, 3);
    set_int(l, c"id", a.id);
    set_int(l, c"category", a.category);
    set_int(l, c"tiles", a.tiles);
    1
}

/// The forest, hill and choke point bindings: (x, y, r or nearest, pick, seed) -> x, y, n
fn area_pick(l: LuaCtx<'_>, kind: i32) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    if !(1..=5).all(|i| is_int(l, i)) {
        return 0;
    }
    let (x, y, r) = (int_at(l, 1), int_at(l, 2), int_at(l, 3));
    if !in_map(x, y) {
        return 0;
    }
    let land = area_at(x, y);
    if land == 0 {
        return 0;
    }
    let mut p =
        EeAiUnitsAreaPick { kind, land, x, y, r, pick: l.to_integer(4), seed: l.to_integer(5), ..Default::default() };
    host_ops::area_pick(&mut p);
    charge(l, s, p.total as i64 * COST_SCAN * 4);
    if p.found == 0 || !p.ok {
        return 0;
    }
    l.push_integer(p.px as i64);
    l.push_integer(p.py as i64);
    l.push_integer(if kind == 2 { p.total } else { p.found } as i64);
    3
}

/// `ai.forest_point(x, y, r, pick, seed)` -> x, y, n: a random point of one of the land's forests near the tile
pub(super) fn lua_forest_point(l: LuaCtx<'_>) -> i32 {
    area_pick(l, 0)
}

/// `ai.hill_point(x, y, r, pick, seed)` -> x, y, n: as ai.forest_point over the land's hills
pub(super) fn lua_hill_point(l: LuaCtx<'_>) -> i32 {
    area_pick(l, 1)
}

/// `ai.choke_point(x, y, nearest, pick, seed)` -> x, y, n: a random point of one of the land's choke points (of the
/// `nearest` nearest when above 0); n all of them
pub(super) fn lua_choke_point(l: LuaCtx<'_>) -> i32 {
    area_pick(l, 2)
}

/// `ai.area_point(id, seed)` -> x, y: a random tile of the area; nil for none or an empty one
pub(super) fn lua_area_point(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let id = l.to_integer(1);
    if id <= 0 {
        return 0;
    }
    let area = host(EE_AI_UNITS_HOST_AREA_BY_ID, CpHandle::NULL, id, 0, 0);
    if area == 0 {
        return 0;
    }
    let mut a = EeAiUnitsArea::default();
    let seed = l.to_integer(2);
    if host_ops::area_point(area as u64, seed, &mut a) == 0 {
        return 0;
    }
    l.push_integer(a.x as i64);
    l.push_integer(a.y as i64);
    2
}

/// `ai.unexplored(x, y, {land = id, sea = false, grid = 8, away = {ax, ay}, skip = {{x, y}, ...}})` -> x, y: the
/// unexplored grid point on the land mass nearest (x, y), scored by its distance less half its distance from away;
/// points within grid of a skip entry left out
pub(super) fn lua_unexplored(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    if !is_int(l, 1) || !is_int(l, 2) || !has_map() {
        return 0;
    }
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let (mut land, mut grid, mut ax, mut ay): (i32, i32, i32, i32) = (0, 8, x, y);
    opt_int(l, 3, c"land", &mut land);
    opt_int(l, 3, c"grid", &mut grid);
    let sea = opt_bool(l, 3, c"sea", false); // over a water body
    let grid = grid.clamp(4, 32);
    s.with_mut(|st| st.ids2.clear());
    if l.type_of(3) == LUA_TTABLE {
        l.get_field(3, c"away");
        if l.type_of(-1) == LUA_TTABLE {
            l.raw_geti(-1, 1);
            l.raw_geti(-2, 2);
            if is_int(l, -2) && is_int(l, -1) {
                ax = int_at(l, -2);
                ay = int_at(l, -1);
            }
            l.pop(2);
        }
        l.pop(1);
        l.get_field(3, c"skip");
        if l.type_of(-1) == LUA_TTABLE {
            let n = l.raw_len(-1) as i64;
            let mut i: i64 = 1;
            while i <= n && i <= 128 {
                l.raw_geti(-1, i);
                if l.type_of(-1) == LUA_TTABLE {
                    l.raw_geti(-1, 1);
                    l.raw_geti(-2, 2);
                    if is_int(l, -2) && is_int(l, -1) {
                        let (sx, sy) = (int_at(l, -2), int_at(l, -1));
                        s.with_mut(|st| {
                            st.ids2.push(sx);
                            st.ids2.push(sy);
                        });
                    }
                    l.pop(2);
                }
                l.pop(1);
                i += 1;
            }
        }
        l.pop(1);
    }
    if land == 0 {
        land = area_near(x, y, sea) as i32;
    }
    let (w, h) = map_size();
    charge(l, s, COST_CALL + ((w / grid + 1) * (h / grid + 1) * 3) as i64);
    let t = read_token();
    let Some(g) = Game::new(&t, me_ptr) else { return 0 };
    let Some(map) = g.world.map() else { return 0 };
    let me_id = g.me.id() as usize;
    let mut best: Option<(i32, i32, i32)> = None;
    let mut gy = grid / 2;
    while gy < h {
        let mut gx = grid / 2;
        while gx < w {
            let fresh = map.tile(gx as i64, gy as i64).is_some_and(|tile| tile.visibility(me_id) == 0);
            let skip = !fresh
                || continent(gx, gy, sea) as i32 != land
                || s.with(|st| st.ids2.as_chunks::<2>().0.iter().any(|p| d2(gx, gy, p[0], p[1]) <= grid * grid));
            if !skip {
                let score = isqrt_up(d2(gx, gy, x, y)) - isqrt_up(d2(gx, gy, ax, ay)) / 2;
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, gx, gy));
                }
            }
            gx += grid;
        }
        gy += grid;
    }
    let Some((_, bx, by)) = best else { return 0 };
    l.push_integer(bx as i64);
    l.push_integer(by as i64);
    2
}

/// `ai.wall_line(x1, y1, x2, y2)` -> {{x, y}, ...}: the tiles a wall between the two lays (EEGetWallLine), in order
pub(super) fn lua_wall_line(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    l.create_table(0, 0);
    if !(1..=4).all(|i| is_int(l, i)) {
        return 1;
    }
    let ends = [[int_at(l, 1), int_at(l, 2)], [int_at(l, 3), int_at(l, 4)]];
    let n = fill_tiles(s, ends, host_ops::wall_line);
    charge(l, s, COST_CALL + n * COST_FIELD * 2);
    push_tiles(l, s);
    1
}

/// `ai.wall_stretches(x1, y1, x2, y2)` -> blocked, {{ax, ay, bx, by, len, level}, ...}: the classic wall planner's
/// look at one wall line (a land building on it or within 2 tiles; the open runs that follow a blocked tile, and
/// whether five level tiles in a row lie on each)
pub(super) fn lua_wall_stretches(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    if !(1..=4).all(|i| is_int(l, i)) || !has_map() {
        l.push_boolean(true);
        l.create_table(0, 0);
        return 2;
    }
    let ends = [[int_at(l, 1), int_at(l, 2)], [int_at(l, 3), int_at(l, 4)]];
    let n = fill_tiles(s, ends, host_ops::wall_line);
    charge(l, s, COST_CALL + n * 25 * COST_SCAN);
    let wall_tiles = EeAiUnitsTiles { xy: s.with(|st| st.tiles.clone()), from: [0; 2], to: [0; 2] };
    let blocked = host_ops::wall_blocked(me_ptr.as_ptr(), &wall_tiles);
    l.push_boolean(blocked);
    l.create_table(0, 0);
    if blocked {
        return 2;
    }
    // the stretches between the blocks: (first, last) indexes into the line, in `sites`
    s.with_mut(|st| st.sites.clear());
    let (mut in_run, mut seen_block, mut run_start) = (false, false, 0usize);
    {
        let t = read_token();
        let map = WorldView::global(&t).and_then(|w| w.map());
        let tiles_len = s.with(|st| st.tiles.len());
        for j in 0..tiles_len {
            let (tx, ty) = s.with(|st| st.tiles[j]);
            // off the map, a forest, or not on land (water, a cliff, space)
            let block = if !map.as_ref().is_some_and(|m| m.tile(tx as i64, ty as i64).is_some())
                || host(EE_AI_UNITS_HOST_FOREST_AT, me_ptr, tx as i64, ty as i64, 0) != 0
            {
                true
            } else {
                let a = area_at(tx, ty);
                let kind = if a != 0 { area_info(a).category } else { 2 };
                matches!(kind, 2..=4) // water, cliff, space
            };
            if block {
                if in_run {
                    in_run = false;
                    s.with_mut(|st| st.sites.push((run_start as i32, j as i32 - 1, 0)));
                }
                seen_block = true;
            } else if seen_block && !in_run {
                in_run = true;
                run_start = j;
            }
        }
    }
    let sites_len = s.with(|st| st.sites.len());
    for k in 0..sites_len {
        let (a, b, _) = s.with(|st| st.sites[k]);
        let (a, b) = (a as usize, b as usize);
        let mut level = false;
        let mut m = 0usize;
        while a + m + 4 <= b && !level {
            let mut five: [(i32, i32); 5] = [(0, 0); 5];
            s.with(|st| five.copy_from_slice(&st.tiles[a + m..a + m + 5]));
            let tiles: [[i32; 2]; 5] = five.map(|(x, y)| [x, y]);
            level = crate::units::ucn_noted::tiles_level(&tiles);
            m += 1;
        }
        let (pa, pb) = s.with(|st| (st.tiles[a], st.tiles[b]));
        l.create_table(0, 6);
        set_int(l, c"ax", pa.0);
        set_int(l, c"ay", pa.1);
        set_int(l, c"bx", pb.0);
        set_int(l, c"by", pb.1);
        set_int(l, c"len", (b - a + 1) as i32);
        set_bool(l, c"level", level);
        l.raw_seti(-2, k as i64 + 1);
    }
    2
}

/// `ai.wall_path(unit, x1, y1, x2, y2)` -> {{x, y}, ...}: the tile path an own unit would take inside the box of
/// the two tiles (the classic wall planner's FindPath with the wall pather)
pub(super) fn lua_wall_path(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    l.create_table(0, 0);
    if !(2..=5).all(|i| is_int(l, i)) || !has_map() {
        return 1;
    }
    let unit = {
        let t = read_token();
        match Game::new(&t, me_ptr) {
            Some(g) if is_int(l, 1) => {
                let raw_id = int_at(l, 1);
                g.own(s, raw_id).map_or(0, |u| u.handle())
            }
            _ => 0,
        }
    };
    if unit == 0 {
        return 1;
    }
    let ends = [[int_at(l, 2), int_at(l, 3)], [int_at(l, 4), int_at(l, 5)]];
    let n = wall_path_tiles(s, unit, ends);
    let area = ((ends[1][0] - ends[0][0]).abs() + 1) * ((ends[1][1] - ends[0][1]).abs() + 1);
    charge(l, s, COST_CALL + area as i64 * COST_SCAN + n * COST_FIELD * 2);
    push_tiles(l, s);
    1
}

/// `ai.wall_route(enemy, x1, y1, x2, y2)` -> handle: the classic wall planner's way from the enemy's centre to the
/// own town (the path manager's request on its coarse graph); one request a player at a time
pub(super) fn lua_wall_route(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_COMMAND);
    if !(1..=5).all(|i| is_int(l, i)) || !has_map() {
        l.push_nil();
        return 1;
    }
    let enemy = int_at(l, 1);
    let ok = {
        let t = read_token();
        Game::new(&t, me_ptr).is_some_and(|g| {
            enemy > 0
                && (enemy as u64) < g.world.num_players()
                && g.world.player(enemy as usize).is_some()
                && class_at(&g, TYPE_CITIZEN).is_some()
        })
    };
    if !ok {
        l.push_nil();
        return 1;
    }
    let (from, to) = ([int_at(l, 2), int_at(l, 3)], [int_at(l, 4), int_at(l, 5)]);
    let handle = route_request(s, enemy as i64, from, to);
    if handle == 0 {
        l.push_nil();
        return 1;
    }
    l.push_integer(handle as i64);
    1
}

/// `ai.wall_route_result(handle)` -> nil while it runs, the tiles {{x, y}, ...} when done (empty: no way), false for
/// a handle it does not hold (read already, or a loaded game)
pub(super) fn lua_wall_route_result(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    let s = StateRef::of(me_ptr);
    charge(l, s, COST_CALL);
    let state = if is_int(l, 1) {
        let h = int_at(l, 1) as i64;
        route_state(s, h)
    } else {
        -2
    };
    if state == -2 {
        l.push_boolean(false);
        return 1;
    }
    if state == -1 {
        l.push_nil();
        return 1;
    }
    charge(l, s, state * COST_FIELD * 2);
    l.create_table(state as c_int, 0);
    let h = int_at(l, 1) as i64;
    s.with_mut(|st| st.tiles.reserve(state as usize));
    route_take(s, h);
    push_tiles(l, s);
    1
}

/// `ai.wall_path`'s search: the own unit's FindPath inside the box of the two tiles (kind 1, 0x32 revs, the wall
/// pather; its PMRQ record) into `s.tiles` -> its length.
#[cfg(not(test))]
fn wall_path_tiles(s: StateRef, unit: u64, ends: [[i32; 2]; 2]) -> i64 {
    use crate::astar::modifier_obj::{handle, new_wall_pather};
    let map = {
        let t = read_token();
        WorldView::global(&t).and_then(|w| w.map()).map_or(0, |m| m.handle())
    };
    let (from, to) = ((ends[0][0] as i32, ends[0][1] as i32), (ends[1][0] as i32, ends[1][1] as i32));
    // `EEAIAStarBounds::Set(from)` then `Extend(to)`
    let window = crate::astar::pm_entry::EePathWindow {
        top: from.1.min(to.1),
        left: from.0.min(to.0),
        bottom: from.1.max(to.1),
        right: from.0.max(to.0),
    };
    let pather = new_wall_pather();
    // SAFETY: live unit, map and wall pather on simulation thread
    let path = { crate::astar::pm_entry::find_path(unit, map, from, to, window, 1, 0x32, handle(&pather)) };
    drop(pather);
    s.with_mut(|st| {
        let v = &mut st.tiles;
        v.clear();
        v.extend(path.iter().map(|p| (p.x as i32, p.y as i32)));
        v.len() as i64
    })
}

#[cfg(test)]
fn wall_path_tiles(s: StateRef, _unit: u64, _ends: [[i32; 2]; 2]) -> i64 {
    s.with_mut(|st| st.tiles.clear());
    0
}

/// The wall routes' requests dropped (a new request, the state's end).
pub(crate) fn routes_clear(s: &mut UnitsState) {
    for (_, r) in std::mem::take(&mut s.routes) {
        // SAFETY: the state's reference
        crate::astar::request::dereference(r);
    }
}

/// `ai.wall_route`'s request (one at a time: a new one drops the old): the path manager's request for the enemy
/// from `from` to `to` on the citizen class's terrain (`RequestPath(enemy, from, to, flags, 2, -1, the wall
/// planner, 1)`) -> its handle (0: none).
#[cfg(not(test))]
fn route_request(s: StateRef, enemy: i64, from: [i32; 2], to: [i32; 2]) -> i64 {
    use crate::astar::modifier_obj::{handle, new_wall_planner};
    use crate::astar::request;
    let old = s.with_mut(|st| std::mem::take(&mut st.routes));
    for (_, r) in old {
        request::dereference(r);
    }
    let citizen = {
        let t = read_token();
        ClassView::by_index(&t, TYPE_CITIZEN as usize).map_or(0, |c| c.handle())
    };
    let flags =
        request::EePathAsgFlags { player: 0, flags: crate::units::gather_spot::class_terrain_flags(citizen, 0) };
    let planner = new_wall_planner(enemy as u32, 0);
    let r = request::request_path(
        enemy as i32 as i64,
        (i64::from(from[0]), i64::from(from[1])),
        (i64::from(to[0]), i64::from(to[1])),
        &flags,
        2,
        -1,
        handle(&planner),
        true,
    );
    drop(planner);
    if r == 0 {
        return 0;
    }
    s.with_mut(|st| {
        st.next_route += 1;
        let handle = i64::from(st.next_route);
        st.routes.insert(handle, r);
        handle
    })
}

#[cfg(test)]
fn route_request(_s: StateRef, _enemy: i64, _from: [i32; 2], _to: [i32; 2]) -> i64 {
    0
}

/// The route `handle`: -2 not held, -1 running, else its path's length.
fn route_state(s: StateRef, handle: i64) -> i64 {
    let Some(r) = s.with(|st| st.routes.get(&handle).copied()) else {
        return -2;
    };
    crate::astar::request::with_request(r, |q| if q.r.done { q.path.len() as i64 } else { -1 }).unwrap_or(-1)
}

/// The route `handle`'s path into `s.tiles`; then the route is dropped.
fn route_take(s: StateRef, handle: i64) {
    let r = s.with_mut(|st| {
        st.tiles.clear();
        st.routes.remove(&handle)
    });
    if let Some(r) = r {
        let tiles: Vec<(i32, i32)> =
            crate::astar::request::with_request(r, |q| q.path.iter().map(|t| (t[0] as i32, t[1] as i32)).collect())
                .unwrap_or_default();
        crate::astar::request::dereference(r);
        s.with_mut(|st| st.tiles.extend(tiles));
    }
}
