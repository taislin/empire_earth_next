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
use crate::cp::placement::PlacementMode;
use crate::world::TechTreeView;

// ---------------------------------------------------------------------------------------------------------------
// Additional Lua command records

/// The next improvement's cost.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsImproveCost {
    pub cost: [i32; 5],
    pub level: i32,
    pub max: i32,
}

/// Building placement request and result.
#[derive(Clone, Copy, Debug)]
pub struct EeAiUnitsPlace<'a> {
    pub unit_type: i32,
    pub mode: PlacementMode,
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

/// What `ai.tuning` reads beyond the computer player's record: the game's options,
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

fn exec(g: &Game<'_>, mode: Execution, id: EEMessageID, values: &[V]) {
    let m = message(id, mode, values);
    case_ops::exec(g, &m);
}

fn tree<'t>(g: &Game<'t>) -> Option<TechTreeView<'t>> {
    g.me.tech_tree()
}

/// The name of a tech into a buffer (the binding pushes it before the buffer goes)
fn tech_name<'a>(l: LuaCtx<'_>, id: i32, buf: &'a mut [u8; 1024]) -> &'a CStr {
    let name = crate::ai::names_db::tech_name(&crate::ai::lua_host::session(l), i64::from(id));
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
fn push_cost(l: LuaCtx<'_>, g: &Game<'_>, node: crate::ids::TechNodeId, unit_type: i32) {
    l.create_table(0, 5);
    let price = tech_ops::Price::for_player(g.me_ptr, node, unit_type);
    let costs = price.paid();
    for (i, name) in RESOURCE_NAMES.iter().enumerate() {
        l.push_integer(costs[i] as i64);
        l.set_field(-2, name);
    }
    l.set_field(-2, c"cost");
    let costs = price.listed();
    l.create_table(0, 5);
    for (i, name) in RESOURCE_NAMES.iter().enumerate() {
        l.push_integer(costs[i] as i64);
        l.set_field(-2, name);
    }
    l.set_field(-2, c"data_cost");
}

// ---------------------------------------------------------------------------------------------------------------
// The class and tech tree queries

/// `ai.can_hurt(attacker_type, target_type)` -> whether the attacker's weapon hurts the target's family (the
/// damage table)
pub(super) fn lua_can_hurt(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    let attacker = class_arg(l, s, 1);
    let target = class_arg(l, s, 2);
    let hurts = input
        .game()
        .and_then(|_| {
            s.read(|world, _| {
                let a = class_at(world, attacker)?;
                let b = class_at(world, target)?;
                let ammo = a.unit_class().fields.mAmmoType;
                let family = b.family() as i32;
                Some(
                    ammo >= 0
                        && family >= 0
                        && !b.unit_class().fields.mIsFlare
                        && world.unit_classes().damage_factor(family, ammo) != 0.,
                )
            })
        })
        .unwrap_or(false);
    l.push_boolean(hurts);
    1
}

/// `ai.damage(attacker_type, target_type)` -> the hit factor (percent) the attacker's weapon does to the target's
/// family (the damage table's row x column; 0: nothing, or a flare).
pub(super) fn lua_damage(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    let attacker = class_arg(l, s, 1);
    let target = class_arg(l, s, 2);
    let pct = input
        .game()
        .and_then(|_| {
            s.read(|world, _| {
                let a = class_at(world, attacker)?;
                let b = class_at(world, target)?;
                let ammo = a.unit_class().fields.mAmmoType;
                let family = b.family() as i32;
                if ammo < 0 || family < 0 || b.unit_class().fields.mIsFlare {
                    return Some(0);
                }
                Some((world.unit_classes().damage_factor(family, ammo) * 100.0).round() as i32)
            })
        })
        .unwrap_or(0);
    l.push_integer(i64::from(pct));
    1
}

/// `ai.toggle(kind)`: the scenario's AI toggle `kind` on this seat (the trigger's Set AI Toggle; upstream
/// `player_ai_toggle`). An unknown kind answers true (the game's default: allowed).
pub(super) fn lua_toggle(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    let Some(g) = input.game() else {
        l.push_boolean(true);
        return 1;
    };
    let kind = l.to_bytes(1).unwrap_or_default();
    let Some(cp) = g.me.player().computer() else {
        l.push_boolean(true);
        return 1;
    };
    let f = &cp.fields;
    let on = match kind {
        b"active" => f.mActive,
        b"cheat" => f.mIsCheating,
        b"attack" => f.mCanAttack,
        b"defend" => f.mCanDefend,
        b"build" => f.mCanBuild,
        b"explore" => f.mCanExplore,
        b"ignore" => f.mIgnoreOthers,
        b"gather" => f.mCanGather,
        _ => true,
    };
    let _ = s;
    l.push_boolean(on);
    1
}

/// `ai.scen_targets()`: this seat's scenario military targets (the trigger's Modify AI Military Target, upstream
/// scen_targets.c) as a list of `{x =, y =, attack =}`; the attack targets a scenario asks for come first.
pub(super) fn lua_scen_targets(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let _s = StateRef::charged(l, me_ptr, COST_CALL);
    let Some(g) = input.game() else {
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

/// `ai.wonders()` -> {victory, to_win, players = {{player, team, count}}, list = {{id, player, team, type, built,
/// x, y}}}: the wonders; a wonder's tile only where the player has explored it (or "sees_all")
pub(super) fn lua_wonders(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    let Some(g) = input.game() else { return 0 };
    let all = crate::ai::next_game::capabilities(me_ptr).is_some_and(|e| e.sees_all);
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
        let team = crate::units::player_body::team_index(&mut crate::units::group_host::GameGroups, p.handle()) as i32;
        l.create_table(0, 3);
        set_int(l, c"player", p.id() as i32);
        set_int(l, c"team", team);
        set_int(
            l,
            c"count",
            p.player()
                .lists
                .as_deref()
                .map_or(0, |lists| lists[crate::units::player_lists::PlayerList::Wonders].len() as i32),
        );
        count += 1;
        l.raw_seti(-3, count);
        let mut cursor = crate::ai::next_scan::Scan::new(g.t, &p);
        while let Some((c, class)) = cursor.next_matching(|world, u| {
            let c = u.complex_unit_in(world)?;
            let class = c.class_in(world)?;
            if c.hit_points() <= 0 || !host_ops::land_building(&class) {
                return None;
            }
            let store = world.tech();
            let node = store.tree_get(tree.tree_id(), class.technology() as i32)?;
            (store.node_data(node)?.fields.mKind == 4).then_some((c, class))
        }) {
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
pub(super) fn lua_class(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_RECORD);
    let unit_type = class_arg(l, s, 1);
    let Some(g) = input.game() else {
        l.push_nil();
        return 1;
    };
    let Some((f, category, building, transport, node, table)) = s.read(|world, _| {
        let c = class_at(world, unit_type)?;
        let node = tree(&g).and_then(|tr| world.tech().tree_get(tr.tree_id(), c.technology() as i32));
        Some((
            c.unit_class().fields,
            category_class(&c, false),
            is_building(&c),
            is_transport(&c),
            node,
            c.links().mImprovements.raw(),
        ))
    }) else {
        l.push_nil();
        return 1;
    };
    l.create_table(0, 16);
    set_type_str(l, s, c"type", unit_type);
    set_str(l, c"category", category);
    set_int(l, c"family", f.mFamily as i32);
    set_int(l, c"tech", f.mTechnology);
    {
        // the cost as the player pays it (0 for a class the player's tree has no node for)
        l.create_table(0, 0);
        let price = node.map(|id| tech_ops::Price::for_player(g.me_ptr, id, TYPE_TOWN_CENTER_L));
        let costs = price.as_ref().map_or([0; 5], tech_ops::Price::paid);
        for (i, name) in RESOURCE_NAMES.iter().enumerate() {
            l.push_integer(costs[i] as i64);
            l.set_field(-2, name);
        }
        l.set_field(-2, c"cost");
        l.create_table(0, 0);
        let listed = price.as_ref().map_or([0; 5], tech_ops::Price::listed);
        for (i, name) in RESOURCE_NAMES.iter().enumerate() {
            l.push_integer(listed[i] as i64);
            l.set_field(-2, name);
        }
        l.set_field(-2, c"data_cost");
    }
    set_bool(l, c"building", building);
    set_int(l, c"size", f.mTileSize);
    set_int(l, c"garrison", f.mGarrisonCapacity);
    set_int(l, c"transport", f.mTransportCapacity);
    set_bool(l, c"can_garrison", f.mCanGarrison);
    set_int(l, c"ai_kind", f.mAIKind as i32);
    l.create_table(3, 0);
    let counters: [i32; 3] = [f.mCounterKind1 as i32, f.mCounterKind2 as i32, f.mCounterKind3 as i32];
    push_ints(l, &counters);
    l.set_field(-2, c"counters");
    set_bool(l, c"attack_unit", f.mIsAttackUnit);
    set_bool(l, c"defense_unit", f.mIsDefenseUnit);
    set_bool(l, c"medic", f.mIsMedic);
    let rate: f32 = f.mConversionRate;
    set_bool(l, c"converts", f.mHasCalamityPowers || rate != 0.0);
    set_bool(l, c"is_transport", transport);
    set_bool(l, c"planet_spaceship", (f.mCategory as u64) == CAT_PLANET_SPACESHIP);
    set_bool(l, c"mine", (f.mFamily as u64) == FAMILY_MINES);
    set_int(l, c"influence", f.mInfluence as i32);
    set_int(l, c"epoch", f.mEpoch as i32);
    set_int(l, c"pop", f.mWeight as i32);
    {
        let d: u8 = f.mDomains;
        let domain = if (d & MOVE_AIR) != 0 && !crate::units::cls_dispatch::flies_over(f.mCategory as usize, d) {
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
    let upgrade = g.me.player().objects.upgrades.get(unit_type as usize).copied().unwrap_or(0);
    if let Some(u) = crate::ai::stats_view(g.t, upgrade) {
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
    if let Some(upg) = ee_data::tables::upgrade_by_addr(table as usize) {
        l.create_table(16, 0);
        let levels: Vec<i32> = crate::units::player::refs_of(g.me_ptr.0)
            .map(|refs| (0..16).map(|i| refs.economy(|e| e.level(unit_type as u32, i as i32))).collect())
            .unwrap_or_else(|| vec![0; 16]);
        for i in 0..16 {
            l.create_table(0, 5);
            set_int(l, c"level", levels[i]);
            set_int(l, c"max", upg.mMaxLevel);
            l.push_number(f64::from(upg.mFactors[i].mOffset));
            l.set_field(-2, c"step");
            l.push_number(f64::from(upg.mFactors[i].mScale));
            l.set_field(-2, c"factor");
            set_int(l, c"points", if (2..=7).contains(&i) { 1 } else { 2 });
            l.raw_seti(-2, i as i64 + 1);
        }
        l.set_field(-2, c"improvements");
    }
    // the damage class the target's armour is picked by and the attack kind whose hit factor the table holds
    set_int(l, c"weapon", f.mWeapon);
    set_int(l, c"ammo", f.mAmmoType);
    set_int(l, c"min_range", centi(f.mMinRange as f32));
    1
}

/// `ai.techs{epoch = n, id = tech, name = data id}` -> the player's tech tree nodes of epochs n..0 (default: the
/// current epoch) in the tree's order, or the one node
pub(super) fn lua_techs(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    let g = input.game();
    let Some((g, tr)) = g.and_then(|g| tree(&g).map(|tr| (g, tr))) else {
        l.create_table(0, 0);
        return 1;
    };
    let mut epoch = s.read(|world, _| world.tech().tree_fields(tr.tree_id()).mCurrentEpoch);
    let mut only: i32 = -1;
    opt_int(l, 1, c"epoch", &mut epoch);
    opt_int(l, 1, c"id", &mut only);
    let name = units_lua::opt_string(l, 1, c"name");
    if let Some(name) = name {
        only = crate::ai::names_db::tech_by_name(&crate::ai::lua_host::session(l), name.to_bytes()) as i32;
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
        s.read(|world, _| ids.extend(world.tech().node_keys_through(tr.tree_id(), epoch)));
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
        // Classify the node's research event from the same database as its
        // fields. Neither table is reloaded during the query. Release the
        // borrow before constructing the Lua record or checking production.
        let Some((node, d, citizen_upgrade, class, producers, first, status, available, obsolete)) =
            s.read(|world, st| {
                let store = world.tech();
                let id = store.tree_get(tr.tree_id(), st.ids[k])?;
                let data = store.node_data(id)?;
                let fields = data.fields;
                let citizen_upgrade = world_ops::citizen_upgrade(world, fields.mResearchedEvent as i32);
                let class = fields.mUnitClass as i32;
                let class = if fields.mMakesUnit && class_at(world, class).is_some() { class } else { -1 };
                let producers = data.unit_classes().len();
                let first = if producers > 0 { data.unit_class(0) as i32 } else { TYPE_CITIZEN };
                Some((
                    id,
                    fields,
                    citizen_upgrade,
                    class,
                    producers,
                    first,
                    *store.fields(id),
                    store.is_available(id),
                    store.is_obsolete(id),
                ))
            })
        else {
            continue;
        };
        l.create_table(0, 18);
        let did: i32 = d.mID;
        set_int(l, c"id", did);
        set_str(l, c"name", tech_name(l, did, &mut buf));
        set_int(l, c"epoch", status.mEpoch);
        set_int(l, c"kind", d.mKind);
        if class >= 0 {
            set_type_str(l, s, c"makes", class);
        }
        set_bool(l, c"counts_toward_epoch", d.mCountsTowardEpoch);
        set_bool(l, c"researched", status.mIsResearched);
        set_bool(l, c"available", available);
        set_bool(l, c"obsolete", obsolete);
        set_int(l, c"obsolete_epoch", status.mObsoleteEpoch);
        l.create_table(producers as c_int, 0);
        let mut plain = false;
        let mut np: i64 = 0;
        for i in 0..producers {
            let Some((producer, ordinary)) = s.read(|world, _| {
                let store = world.tech();
                let producer = store.node_data(node)?.unit_class(i) as i32;
                let tech = class_at(world, producer)?.technology();
                let ordinary = store
                    .tree_get(tr.tree_id(), tech as i32)
                    .and_then(|id| store.node_data(id))
                    .is_some_and(|other| !crate::tech::tree::is_epoch_id(other.fields.mID, store.epoch_count()))
                    && producer != TYPE_CITIZEN
                    && producer != TYPE_CITIZEN_2;
                Some((producer, ordinary))
            }) else {
                continue;
            };
            let pname = type_name_copy(l, s, producer);
            l.push_cstr(pname.as_cstr());
            np += 1;
            l.raw_seti(-2, np);
            plain |= ordinary;
        }
        l.set_field(-2, c"producers");
        set_bool(l, c"plain_producer", plain);
        push_cost(l, &g, node, if class >= 0 { class } else { TYPE_CITIZEN });
        let produce = |afford| crate::cp::player_game::ee_cp_pl_can_produce(me_ptr.0, did, first, 1, afford, 3, None);
        set_bool(l, c"producible", produce(false));
        set_bool(l, c"affordable", produce(true));
        set_bool(l, c"citizen_upgrade", citizen_upgrade);
        n += 1;
        l.raw_seti(-2, n);
    }
    1
}

/// `ai.epoch(n)` -> epoch n's node: id, name, required_sol, current_sol, cost, available, researched; nil off the
/// tree
pub(super) fn lua_epoch(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let state = StateRef::charged(l, me_ptr, COST_RECORD);
    let index: i64 = if is_int(l, 1) { l.to_integer(1) as i32 as i64 } else { -1 };
    let g = input.game();
    let found = g.as_ref().and_then(|g| {
        let tr = tree(g)?;
        state.read(|world, _| {
            let store = world.tech();
            if !(0..i64::from(store.epoch_count())).contains(&index) {
                return None;
            }
            let epoch = store.tree(tr.tree_id())?.epoch(index)?;
            let id = store.node_data(epoch)?.fields.mID;
            let node = store.tree_get(tr.tree_id(), id)?;
            Some((
                *store.fields(epoch),
                node,
                store.node_data(node).map_or(-1, |d| d.fields.mID),
                store.is_available(node),
                store.fields(node).mIsResearched,
            ))
        })
    });
    let (Some(g), Some((e, node, id, available, researched))) = (g.as_ref(), found) else {
        l.push_nil();
        return 1;
    };
    let mut buf = [0u8; 1024];
    l.create_table(0, 8);
    set_int(l, c"id", id);
    set_str(l, c"name", tech_name(l, id, &mut buf));
    set_int(l, c"required_sol", e.mRequiredSOL);
    set_int(l, c"current_sol", e.mCurrentSOL);
    push_cost(l, g, node, TYPE_TOWN_CENTER_L);
    set_bool(l, c"available", available);
    set_bool(l, c"researched", researched);
    1
}

/// `ai.improve_cost(class, what)` -> {food=, wood=, stone=, gold=, iron=, level=, max=}: the next level's cost of a
/// class's improvement (what: "attack", "hit_points", "range", "speed" or its number), or nil
pub(super) fn lua_improve_cost(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    let unit_type = class_arg(l, s, 1);
    let mut what: i32 = -1;
    if is_int(l, 2) {
        what = int_at(l, 2);
    } else if l.type_of(2) == LUA_TSTRING {
        what = l.to_cstr(2).map_or(-1, |name| units_lua::improvement_kind(name.to_bytes()));
    }
    let mut c = EeAiUnitsImproveCost::default();
    if unit_type < 0 || what < 0 {
        return 0;
    }
    let Some(g) = input.game() else { return 0 };
    if !case_ops::improve_cost(&g, unit_type, what, &mut c) {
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
pub(super) fn lua_tuning(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    StateRef::charged(l, me_ptr, COST_CALL + 40 * COST_RECORD / 10);
    let Some(g) = input.game() else { return 0 };
    let Some(cp) = g.me.player().computer().map(|c| &c.fields) else { return 0 };
    let mut tu = EeAiUnitsTuning::default();
    host_ops::tuning(&g, &mut tu);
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

/// The game does not implement the Lua voice and identity setters (say, name,
/// color or civ). Keep their binding, call budget and false result.
pub(super) fn unsupported_identity(l: LuaCtx<'_>) -> i32 {
    StateRef::charged(l, me_of(l), COST_CALL);
    l.push_boolean(false);
    1
}

/// `ai.chat()` -> the next in-game chat line since the last call: `text, player`, or nil
pub(super) fn lua_chat(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    StateRef::charged(l, me_ptr, COST_CALL);
    let line = crate::ai::chat::poll(&crate::ai::lua_host::session(l));
    match line {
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
pub(super) fn lua_llm(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    StateRef::charged(l, me_ptr, COST_CALL);
    let player = input.game().map_or(0, |g| g.me.id() as i32);
    let kind = l.type_of(1);
    if kind == LUA_TNONE || kind == LUA_TNIL || kind == LUA_TNUMBER {
        let since = if kind == LUA_TNUMBER { l.to_integer(1) as u64 } else { 0 };
        let reply = crate::ai::llm::poll(&crate::ai::lua_host::session(l), player, since);
        match reply {
            Some((answer, seq)) => {
                l.push_bytes(&answer);
                l.push_integer(seq as i64);
            }
            None => {
                l.push_nil();
                let seq = crate::ai::llm::seq(&crate::ai::lua_host::session(l), player);
                l.push_integer(seq as i64);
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
        crate::ai::llm::configure(
            &crate::ai::lua_host::session(l),
            &url,
            &key,
            &model,
            enabled,
            timeout,
            think,
            max_tokens,
            temperature,
            &extra,
        );
        l.push_boolean(true);
        return 1;
    }
    if kind == LUA_TSTRING {
        let prompt = l.to_cstr(1).map_or(&[][..], |s| s.to_bytes());
        let system = l.to_cstr(2).map(|s| s.to_bytes());
        let seq = crate::ai::llm::request(&crate::ai::lua_host::session(l), player, system, prompt);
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
pub(super) fn lua_improve(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
    let id = if is_int(l, 1) { int_at(l, 1) } else { 0 };
    let unit = g.own(s, id);
    let Some(unit) = unit.filter(|_| is_int(l, 2) && (0..=15).contains(&l.to_integer(2))) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    let improvement = int_at(l, 2);
    let unit_type = unit.class().map_or(0, |c| c.unit_type()) as i64;
    if !crate::units::player::refs_of(me_ptr.0)
        .is_some_and(|refs| refs.economy(|e| e.can_buy(unit_type as u32, improvement as i32, None)))
    {
        return result(l, CANNOT_AFFORD, 0, 0);
    }
    exec(
        &g,
        Execution::Borrowed,
        EEMessageID::kMessageImproveUnit,
        &[V::I(unit.id() as i64), V::I(improvement as i64)],
    );
    result(l, OK, 1, 0)
}

/// `ai.gate(type, x, y)`: a gate of the class over the finished wall pieces at the tile, at once (EEBuildGate);
/// cannot_place where no wall of five finished pieces lies
pub(super) fn lua_gate(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
    let named = l.type_of(1) == LUA_TNIL || (l.type_of(1) == LUA_TSTRING && l.str_eq(1, c"gate"));
    let unit_type = if named && tree(&g).is_some() { world_ops::gate_class(&g) } else { class_arg(l, s, 1) };
    let tech = s.read(|world, _| {
        class_at(world, unit_type)
            .filter(|c| {
                use crate::units::kinds::{EE_CLASS_KIND_GATE, EE_UNIT_CLASS_KINDS};
                c.category() < 256 && EE_UNIT_CLASS_KINDS[c.category() as usize] & EE_CLASS_KIND_GATE != 0
            })
            .map(|c| {
                let id = c.technology();
                (id, tree(&g).and_then(|tr| world.tech().tree_get(tr.tree_id(), id as i32)).is_some())
            })
    });
    let Some((tech, known)) = tech.filter(|_| is_int(l, 2) && is_int(l, 3)) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    let (x, y) = (int_at(l, 2), int_at(l, 3));
    let Some(map) = g.world.map().filter(|m| m.tile(x as i64, y as i64).is_some()) else {
        return result(l, BAD_ARGUMENT, 0, 0);
    };
    if !known {
        s.with_mut(|st| st.ids2.clear());
        trace_cmd(&g, s, "gate", NOT_IN_EPOCH, 0, unit_type, 0);
        return result(l, NOT_IN_EPOCH, 0, 0);
    }
    let side = host_ops::gate_side(me_ptr, s, map.handle(), x, y);
    if side == 0 {
        trace_cmd(&g, s, "gate", CANNOT_PLACE, 0, unit_type, x * 10000 + y);
        return result(l, CANNOT_PLACE, 0, 0);
    }
    let me_id = g.me.id() as i64;
    exec(
        &g,
        Execution::AsIs,
        EEMessageID::kMessageBuildGate,
        &[V::P(x as f32, y as f32), V::I(tech), V::I(side), V::I(me_id)],
    );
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
pub(super) fn lua_tribute(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    s.with_mut(|st| st.ids2.clear());
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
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
            world_ops::tribute(&g, other, RESOURCE_FOOD + k as u64, a);
        }
    }
    trace_cmd(&g, s, "tribute", OK, 1, other, total);
    result(l, OK, 1, 0)
}

/// `ai.request_help(player, n)`: ask another AI for up to `n` soldiers (the event `help_request`)
pub(super) fn lua_request_help(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    StateRef::charged(l, me_ptr, COST_COMMAND);
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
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
pub(super) fn lua_trade(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    s.with_mut(|st| st.ids2.clear());
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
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
        Execution::BorrowedChecked,
        EEMessageID::kMessageExchangeResources,
        &[V::I(sell as i64), V::I(resource as i64), V::I((n == 5) as i64)],
    );
    trace_cmd(&g, s, "trade", OK, n, resource, sell as i32);
    result(l, OK, n, 0)
}

/// `ai.diplomacy(player, "ally" or "enemy")`: the stance towards another player
pub(super) fn lua_diplomacy(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    s.with_mut(|st| st.ids2.clear());
    let Some(g) = input.game() else { return result(l, BAD_ARGUMENT, 0, 0) };
    let other = other_player(l, &g);
    let stance: &[u8] = if l.type_of(2) == LUA_TSTRING { l.to_cstr(2).map_or(&b""[..], CStr::to_bytes) } else { b"" };
    let ally = stance == b"ally";
    if other < 0 || (!ally && stance != b"enemy") {
        return result(l, BAD_ARGUMENT, 0, 0);
    }
    let v = if ally { 0 } else { 1 };
    let target = g.world.player(other as usize).expect("validated target").handle();
    g.commands.expect("diplomacy command binding").0.set_diplomacy(crate::units::player_diplomacy::WorldStance {
        ids: [g.me.id(), other as u32],
        players: [g.me.handle(), target],
        stance: v as u32,
        map: g.world.map().is_some(),
    });
    trace_cmd(&g, s, "diplomacy", OK, 1, other, v as i32);
    result(l, OK, 1, 0)
}

/// `ai.garrison_fill(id, n)` -> ok: an own finished building's garrison raised by n with no citizen going in (only
/// for an AI whose manifest entry declares "fills_garrison")
pub(super) fn lua_garrison_fill(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    if !crate::ai::next_game::capabilities(me_ptr).is_some_and(|e| e.fills_garrison) || !is_int(l, 1) || !is_int(l, 2) {
        l.push_boolean(false);
        return 1;
    }
    let Some(g) = input.game() else {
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
            let fields = c.complex_fields();
            let count = (fields.mGarrisonCount as i32).wrapping_add(n);
            done = crate::units::cu_cargo::add_garrison(
                &mut crate::units::cu_body::game::Game::default(),
                c.handle() as u64,
                count as i64,
                fields.mGarrisonPopulation as i32 as i64,
            );
        }
    }
    trace(me_ptr, c"next.garrison_fill", &format!("id={} n={} done={}", int_at(l, 1), n, done as i32));
    l.push_boolean(done);
    1
}

/// TEST ONLY (EE_AI_TEST_SPAWN=1): `ai.test_spawn(type, x, y, player)` -> true: the cheat's unit (EEMHackANewUnit)
/// is made. Off: false
pub(super) fn lua_test_spawn(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    let unit_type = class_arg(l, s, 1);
    let Some(g) = input.game() else {
        l.push_boolean(false);
        return 1;
    };
    if !g.me.player().ai_session().inputs().test_spawn
        || unit_type < 0
        || s.read(|world, _| unit_type as usize >= world.unit_classes().len())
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
        Execution::Borrowed,
        EEMessageID::kMessageHackANewUnit,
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
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    let unit_type = class_arg(l, s, 1);
    if unit_type < 0 || !is_int(l, 2) || !is_int(l, 3) {
        l.push_boolean(false);
        return 1;
    }
    let ok = host_ops::can_place(me_ptr, unit_type, int_at(l, 2), int_at(l, 3));
    l.push_boolean(ok);
    1
}

/// `ai.enemy_near(x, y)` -> whether armed enemy units stand near the tile: the seat's threat memory, or with
/// "sees_all" the classic's influence regions through the fog
pub(super) fn lua_enemy_near(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    StateRef::charged(l, me_ptr, COST_CALL + 20 * COST_SCAN);
    let Some(g) = input.game() else {
        l.push_boolean(false);
        return 1;
    };
    let Some(map) = g.world.map().filter(|_| is_int(l, 1) && is_int(l, 2)) else {
        l.push_boolean(false);
        return 1;
    };
    let (x, y) = (int_at(l, 1), int_at(l, 2));
    let near = crate::ai::next_game::enemy_near(&g, &map, x, y);
    l.push_boolean(near);
    1
}

/// `ai.site_blocked(resource)` -> nil when gatherers may go to the resource, else why not
pub(super) fn lua_site_blocked(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    StateRef::charged(l, me_ptr, COST_CALL + 400);
    let id = if is_int(l, 1) { l.to_integer(1) as i32 } else { 0 };
    let kind = crate::ai::next_game::next_site_blocked(me_ptr, id).0;
    if kind <= 0 || kind >= 6 {
        return 0;
    }
    l.push_cstr(BLOCKED[kind as usize]);
    1
}

/// `ai.build_unsafe(x, y)` -> nil when builders may go to the tile, else why not
pub(super) fn lua_build_unsafe(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    StateRef::charged(l, me_ptr, COST_CALL + 400);
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let kind = crate::ai::next_game::next_build_unsafe(me_ptr, int_at(l, 1), int_at(l, 2));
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
    let s = StateRef::of(l, me_ptr);
    let unit_type = class_arg(l, s, 1);
    let mode: &[u8] = if l.type_of(2) == LUA_TSTRING { l.to_cstr(2).map_or(&b""[..], CStr::to_bytes) } else { b"" };
    let mode = PlacementMode::from_name(mode);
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
            read_ids(l, top, s);
        }
        l.pop(1);
    }
    let first = first.max(0);
    let last = last.min(30);
    let Some(mode) = mode.filter(|_| unit_type >= 0) else {
        charge(l, s, COST_CALL);
        return 0;
    };
    let rings = mode.charged_rings(last);
    let ids_len = s.with(|st| st.ids.len() as i64);
    charge(l, s, COST_CALL + (2 * rings + 1) * (2 * rings + 1) * 6 + ids_len * 50);
    let units = s.with(|st| st.ids.clone());
    let mut p = EeAiUnitsPlace {
        unit_type,
        mode,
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

// (90..93 were the wall path and the wall routes' request, state and take: Rust since the paths lane's round 2,
// wall_path_tiles and the route functions below over ee_sim::astar pm_entry.rs and request.rs)

/// An area's facts.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAiUnitsArea {
    pub id: i32,
    pub category: i32,
    pub tiles: i32,
    pub x: i32,
    pub y: i32,
}

/// Area choice: `kind` 0 the land's forests, 1 its hills (those whose hull holds (x, y) or comes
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

use super::host_ops::area_at;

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

fn in_map(input: BindingWorld<'_>, x: i32, y: i32) -> bool {
    let (w, h) = host_ops::map_size(input.map().is_some());
    x >= 0 && y >= 0 && x < w && y < h
}

/// `ai.water_sites(x, y, {max = 64})` -> {{x, y}, ...}: the water tiles by the shore for docks, nearest first: the
/// largest water body's shore next to the land mass at (x, y) and the tiles round it, explored ones only
pub(super) fn lua_water_sites(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    l.create_table(0, 0);
    if !is_int(l, 1) || !is_int(l, 2) || input.map().is_none() {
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
    let (w, h) = host_ops::map_size(true);
    {
        let Some(g) = input.game() else { return 1 };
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
pub(super) fn lua_area(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    StateRef::charged(l, me_ptr, COST_CALL);
    let mut area = 0u64;
    if is_int(l, 1) && is_int(l, 2) {
        let (x, y) = (int_at(l, 1), int_at(l, 2));
        if in_map(input, x, y) {
            area = area_at(x, y);
        }
    } else if is_int(l, 1) {
        let id = l.to_integer(1);
        if id > 0 {
            area = host_ops::area_by_id(id);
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
fn area_pick(l: LuaCtx<'_>, input: BindingWorld<'_>, kind: i32) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_CALL);
    if !(1..=5).all(|i| is_int(l, i)) {
        return 0;
    }
    let (x, y, r) = (int_at(l, 1), int_at(l, 2), int_at(l, 3));
    if !in_map(input, x, y) {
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
pub(super) fn lua_forest_point(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    area_pick(l, input, 0)
}

/// `ai.hill_point(x, y, r, pick, seed)` -> x, y, n: as ai.forest_point over the land's hills
pub(super) fn lua_hill_point(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    area_pick(l, input, 1)
}

/// `ai.choke_point(x, y, nearest, pick, seed)` -> x, y, n: a random point of one of the land's choke points (of the
/// `nearest` nearest when above 0); n all of them
pub(super) fn lua_choke_point(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    area_pick(l, input, 2)
}

/// `ai.area_point(id, seed)` -> x, y: a random tile of the area; nil for none or an empty one
pub(super) fn lua_area_point(l: LuaCtx<'_>) -> i32 {
    let me_ptr = me_of(l);
    StateRef::charged(l, me_ptr, COST_CALL);
    if !is_int(l, 1) || !is_int(l, 2) {
        return 0;
    }
    let id = l.to_integer(1);
    if id <= 0 {
        return 0;
    }
    let area = host_ops::area_by_id(id);
    if area == 0 {
        return 0;
    }
    let mut a = EeAiUnitsArea::default();
    let seed = l.to_integer(2);
    if host_ops::area_point(area, seed, &mut a) == 0 {
        return 0;
    }
    l.push_integer(a.x as i64);
    l.push_integer(a.y as i64);
    2
}

/// `ai.unexplored(x, y, {land = id, sea = false, grid = 8, away = {ax, ay}, skip = {{x, y}, ...}})` -> x, y: the
/// unexplored grid point on the land mass nearest (x, y), scored by its distance less half its distance from away;
/// points within grid of a skip entry left out
pub(super) fn lua_unexplored(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    if !is_int(l, 1) || !is_int(l, 2) || input.map().is_none() {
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
    let (w, h) = host_ops::map_size(true);
    charge(l, s, COST_CALL + ((w / grid + 1) * (h / grid + 1) * 3) as i64);
    let Some(g) = input.game() else { return 0 };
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
    let s = StateRef::of(l, me_ptr);
    l.create_table(0, 0);
    if !(1..=4).all(|i| is_int(l, i)) {
        return 1;
    }
    let ends = [[int_at(l, 1), int_at(l, 2)], [int_at(l, 3), int_at(l, 4)]];
    let n = fill_tiles(s, ends, |t| host_ops::wall_line(t, &crate::ai::lua_host::session(l).shared.recording));
    charge(l, s, COST_CALL + n * COST_FIELD * 2);
    push_tiles(l, s);
    1
}

/// `ai.wall_stretches(x1, y1, x2, y2)` -> blocked, {{ax, ay, bx, by, len, level}, ...}: the classic wall planner's
/// look at one wall line (a land building on it or within 2 tiles; the open runs that follow a blocked tile, and
/// whether five level tiles in a row lie on each)
pub(super) fn lua_wall_stretches(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    if !(1..=4).all(|i| is_int(l, i)) || input.map().is_none() {
        l.push_boolean(true);
        l.create_table(0, 0);
        return 2;
    }
    let ends = [[int_at(l, 1), int_at(l, 2)], [int_at(l, 3), int_at(l, 4)]];
    let n = fill_tiles(s, ends, |t| host_ops::wall_line(t, &crate::ai::lua_host::session(l).shared.recording));
    charge(l, s, COST_CALL + n * 25 * COST_SCAN);
    let blocked = host_ops::wall_blocked(me_ptr, s, input.map().map_or(0, |m| m.handle()));
    l.push_boolean(blocked);
    l.create_table(0, 0);
    if blocked {
        return 2;
    }
    // the stretches between the blocks: (first, last) indexes into the line, in `sites`
    s.with_mut(|st| st.sites.clear());
    let (mut in_run, mut seen_block, mut run_start) = (false, false, 0usize);
    {
        let map = input.map();
        let tiles_len = s.with(|st| st.tiles.len());
        for j in 0..tiles_len {
            let (tx, ty) = s.with(|st| st.tiles[j]);
            // off the map, a forest, or not on land (water, a cliff, space)
            let block = if !map.as_ref().is_some_and(|m| m.tile(tx as i64, ty as i64).is_some())
                || host_ops::forest_at(tx, ty)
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
pub(super) fn lua_wall_path(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::of(l, me_ptr);
    l.create_table(0, 0);
    if !(2..=5).all(|i| is_int(l, i)) {
        return 1;
    }
    let (unit, map) = {
        let Some(g) = input.game() else { return 1 };
        let Some(map) = g.world.map() else { return 1 };
        if !is_int(l, 1) {
            return 1;
        }
        let unit = g.own(s, int_at(l, 1)).map_or(0, |u| u.handle());
        (unit, map.handle())
    };
    if unit == 0 {
        return 1;
    }
    let ends = [[int_at(l, 2), int_at(l, 3)], [int_at(l, 4), int_at(l, 5)]];
    let n = wall_path_tiles(s, unit, map, ends);
    let area = ((ends[1][0] - ends[0][0]).abs() + 1) * ((ends[1][1] - ends[0][1]).abs() + 1);
    charge(l, s, COST_CALL + area as i64 * COST_SCAN + n * COST_FIELD * 2);
    push_tiles(l, s);
    1
}

/// `ai.wall_route(enemy, x1, y1, x2, y2)` -> handle: the classic wall planner's way from the enemy's centre to the
/// own town (the path manager's request on its coarse graph); one request a player at a time
pub(super) fn lua_wall_route(l: LuaCtx<'_>, input: BindingWorld<'_>) -> i32 {
    let me_ptr = input.player;
    let s = StateRef::charged(l, me_ptr, COST_COMMAND);
    if !(1..=5).all(|i| is_int(l, i)) {
        l.push_nil();
        return 1;
    }
    let enemy = int_at(l, 1);
    let citizen = input.game().and_then(|g| {
        if g.world.map().is_none() || enemy <= 0 || enemy as u64 >= g.world.num_players() {
            return None;
        }
        g.world.player(enemy as usize)?;
        s.read(|world, _| world.unit_classes().handle_at(TYPE_CITIZEN as usize))
    });
    let Some(citizen) = citizen else {
        l.push_nil();
        return 1;
    };
    let (from, to) = ([int_at(l, 2), int_at(l, 3)], [int_at(l, 4), int_at(l, 5)]);
    let handle = route_request(s, enemy as i64, citizen, from, to);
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
    let s = StateRef::charged(l, me_ptr, COST_CALL);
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
fn wall_path_tiles(s: StateRef, unit: u64, map: u64, ends: [[i32; 2]; 2]) -> i64 {
    use crate::astar::modifier_obj::{handle, new_wall_pather};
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
fn wall_path_tiles(s: StateRef, _unit: u64, _map: u64, _ends: [[i32; 2]; 2]) -> i64 {
    s.with_mut(|st| st.tiles.clear());
    0
}

/// `ai.wall_route`'s request (one at a time: a new one drops the old): the path manager's request for the enemy
/// from `from` to `to` on the citizen class's terrain (`RequestPath(enemy, from, to, flags, 2, -1, the wall
/// planner, 1)`) -> its handle (0: none).
#[cfg(not(test))]
fn route_request(s: StateRef, enemy: i64, citizen: u64, from: [i32; 2], to: [i32; 2]) -> i64 {
    use crate::astar::modifier_obj::{handle, new_wall_planner};
    use crate::astar::request;
    s.change(RouteChange::Clear(s.key));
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
fn route_request(_s: StateRef, _enemy: i64, _citizen: u64, _from: [i32; 2], _to: [i32; 2]) -> i64 {
    0
}

/// The route `handle`: -2 not held, -1 running, else its path's length.
fn route_state(s: StateRef, handle: i64) -> i64 {
    s.read(|world, st| st.route_length(world, handle))
}

/// The route `handle`'s path into `s.tiles`; then the route is dropped.
fn route_take(s: StateRef, handle: i64) {
    s.change(RouteChange::Take(s.key, handle));
}
