//! The unit host's world calls whose C++ was more than one statement (the units' lane, round 8; were EEUnitHost.cpp's
//! `ee_units_host_*` bodies): the map height, the town patrol point, the build and repair orders, the patrol routes,
//! the path's point, the wall plan, the building, the farms and their drop sites, the calamity class and its casters,
//! the ghost test, the garrison's rally load, the load goals, the transport filter, the research node and the cheat's
//! units. The simulation resolves unit IDs through the registry. Each invocation owns its working tile,
//! placement and farm search state.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::host::{
    EE_UNITS_LOAD_CAN_GARRISON, EE_UNITS_LOAD_MOVES, EE_UNITS_LOAD_TRANSPORT, EE_UNITS_RESEARCH_BUNDESWEHR,
    EE_UNITS_RESEARCH_EPOCH, EE_UNITS_RESEARCH_FOUND, EE_UNITS_RESEARCH_HERO, EE_UNITS_RESEARCH_MAKES_UNIT,
};

const NONE: u32 = u32::MAX;
const UNIT_TYPE_FARM: u32 = 0x2a;
const GOAL_LOAD_GARRISON: u8 = 12;
const ACTION_PREPARE_TO_MOVE: i64 = 8000;
const ACTION_PICKED_UP_LOADABLE_UNITS: i64 = 12003;

#[derive(Clone, Copy)]
pub enum Creation {
    Unit { kind: i32, handle: u64 },
    Building(u64),
}

#[derive(Default)]
pub struct ResearchProperties {
    pub kind: i32,
    pub hero: bool,
    pub bundeswehr: bool,
    pub makes_unit: bool,
}

/// Read the technology and its production flags against the same player and class table.
pub(super) struct ResearchOptions(pub i32);

impl super::player::PlayerQuery for ResearchOptions {
    type Output = Option<ResearchProperties>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        if player == 0 {
            return None;
        }
        let node = super::player::PlayerQuery::read(crate::tech::nodes::PlayerTechnology(self.0), world, player)?;
        Some(ResearchProperties::from_node(world, node))
    }
}

impl ResearchProperties {
    fn from_node(world: &crate::World, node: crate::ids::TechNodeId) -> Self {
        // A registered node still counts as found before its data is attached.
        let Some(data) = world.tech().node_data(node) else { return Self::default() };
        let class = data.fields.mUnitClass;
        let hero = class > 0
            && world
                .unit_classes()
                .at(class as usize)
                .is_some_and(|c| c.fields.mAIKind == crate::unit_ids::EEUnitAIKind::kAIKindHero as u32);
        let power = crate::tech_consts::EECivPowerID::kCivPowerBundeswehr as i32;
        let bundeswehr = world.tech().civ.power(power).is_some_and(|p| data.fields.mPrerequisite1 == p.mTechnology);
        Self { kind: data.fields.mKind, hero, bundeswehr, makes_unit: data.fields.mMakesUnit }
    }
}

pub trait UnitProperties {
    fn map_tile(&mut self, x: i64, y: i64) -> u64;
    fn tile_height(&mut self, tile: u64) -> f32;
    fn object_id(&mut self, unit: u64) -> u32;
    fn set_shift_queued(&mut self, unit: u32);
    fn player_id(&mut self, player: u64) -> u32;
    fn resolve_unit(&mut self, unit: u32) -> u64;
    fn max_velocity(&mut self, unit: u32) -> f32;
    fn goal_state(&mut self, unit: u32) -> u64;
    fn goal_kind(&mut self, goal: u64) -> u8;
    fn has_tile_node(&mut self, unit: u64) -> bool;
    fn can_garrison(&mut self, unit: u32) -> bool;
}

pub trait ResearchQueries {
    fn tech_class(&mut self, player: u64, technology: i64) -> u64;
    fn tech_node(&mut self, player: u64, technology: i64) -> u64;
    fn research_properties(&mut self, player: u64, technology: i32) -> Option<ResearchProperties>;
}

pub trait UnitOrders {
    fn start_linked_action(&mut self, id: u32, action: i64);
    fn linked_action_changed(&mut self, id: u32);
    fn start_unit_action(&mut self, id: u32, action: i64);
    fn unit_action_changed(&mut self, id: u32);
    fn create_building(&mut self, kind: i32, player: i32, tile: [i32; 2]) -> u64;
    fn is_transport(&mut self, id: u32) -> bool;
    fn add_build_target(&mut self, id: u32, target: u32);
    fn order_repair(&mut self, id: u32, target: u32);
    fn set_goal(&mut self, id: u32, goal: u64);
    fn is_epoch(&mut self, tech: i64) -> bool;
    fn load_valid(&mut self, goal: u64) -> bool;
    fn nearest_town_point(&mut self, unit: u32, town: u64) -> Option<u32>;
    fn add_patrol_group(&mut self, player: u64, group: u64);
    fn load_goal(&mut self, id: u32) -> u64;
    fn delete_goal(&mut self, goal: u64);
    fn goal_clone(&mut self, goal: u64) -> u64;
    fn load_tile(&mut self, goal: u64) -> [i32; 2];
    fn find_free_farm(&mut self, unit: u64, ring: &mut i32) -> u64;
    fn goal_patrol_group(&mut self, goal: u64) -> u64;
    fn unit_blocks(&mut self, first: u32, other: u64) -> bool;
}

pub trait PlacementServices {
    /// Complete unit readiness and return any sound for the local player.
    fn finish_placement(&mut self, source: Creation, player: i64);
    fn can_cast_at(&mut self, unit: u32, class: u64, point: [i32; 2], target: u32) -> i32;
}

/// Services used by unit orders, placement, patrol and research.
pub trait UhHost: PlacementServices + UnitOrders + ResearchQueries + UnitProperties {
    /// The node's class and command metadata in one manager lookup.
    fn technology_calamity(
        &mut self,
        player: u64,
        technology: i32,
    ) -> Option<crate::tech::calamity_class::ClassSnapshot>;
    /// The tile list in traversal order, detached before the first unit callback.
    fn snapshot_units(&mut self, _tile: u64) -> Vec<u64> {
        Vec::new()
    }

    fn mesh_height(&mut self, point: [f32; 2]) -> f32;
    fn closest_tile(&mut self, tile: [i32; 2]) -> (u64, i32, i32);
    fn nearest_footprint(&mut self, first: u32, other: u64, tile: [i32; 2]) -> [i32; 2];
    fn ground_point(&mut self, point: [f32; 2]) -> [f32; 3];
    fn create_at(&mut self, unit_type: i32, player: i32, transform: [[f32; 4]; 4]) -> u64;
    /// Allocate the route and resolve its owner's player ID.
    fn pg_new(&mut self, player: u64) -> (u64, u32);
    /// `ee_units_pg_add_point(group, x, y, player)`
    fn pg_add_point(&mut self, group: u64, x: f32, y: f32, player: u32);
    /// `ee_units_pg_dereference(group)`
    fn pg_dereference(&mut self, group: u64);
    /// `ee_units_uu_plan_wall(start, end, class, player, 1, 0, pieces)`
    fn plan_wall(&mut self, start: (f32, f32), end: (f32, f32), class: u64, player: u64) -> Vec<u64>;
    /// `ee_units_uu_farm_drop_sites(farm, sites)`
    fn farm_drop_sites(&mut self, farm: u64) -> (bool, Vec<u64>);
    /// complex unit `unit`'s farm sort key
    fn farm_key(&mut self, unit: u64) -> FarmKey;
    /// `EEUGRust::NewLoad(kind, container, units, arg)` (the units sorted by id, none twice)
    fn new_load(&mut self, kind: u8, container: u64, units: &mut Vec<u64>, arg: bool) -> u64;
    /// load goal `goal`'s `AddLoadUnits(units)`
    fn add_load_units(&mut self, goal: u64, units: &[u64]);
    /// complex unit `transport`'s transport class's `FilterLoadable(units, transport, rejected)`
    fn filter_loadable(&mut self, transport: u64, units: &mut Vec<u64>, rejected: &mut Vec<u64>);
}

/// A farm's sort key: built, paid for, its tile (units round 22: was ee_game msg_objs.rs's `EeGamecppFarmKey`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FarmKey {
    pub built: bool,
    pub paid: bool,
    pub tile_x: i32,
    pub tile_y: i32,
}

/// EETileDistanceLess::DistanceSquared: the tile's squared distance from the center (the C++'s `long`s).
pub fn distance_squared(cx: i32, cy: i32, k: &FarmKey) -> i32 {
    let dy = cy.wrapping_sub(k.tile_y);
    let dx = cx.wrapping_sub(k.tile_x);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

/// The farms' order: built before paid-for before the rest, the nearer first in a tier (EEMBuildUnit's sort,
/// EETileDistanceLess); `greater` the smart farmers' (EEFarmDistanceGreater): unpaid before paid-for before built, the
/// farther first in a tier.
pub fn farm_order(cx: i32, cy: i32, a: &FarmKey, b: &FarmKey, greater: bool) -> bool {
    let (da, db) = (distance_squared(cx, cy, a), distance_squared(cx, cy, b));
    let near = if greater { da > db } else { da < db };
    if a.built {
        return b.built && near || !greater && !b.built;
    }
    if b.built {
        return greater;
    }
    if a.paid {
        return b.paid && near || !greater && !b.paid;
    }
    if b.paid {
        return greater;
    }
    near
}

/// `ee_units_host_map_height`: the map's height at (x, y).
pub fn map_height<H: UhHost + ?Sized>(h: &mut H, x: f32, y: f32) -> f32 {
    h.mesh_height([x, y])
}

/// The nearest town's patrol point nearest to the unit's tile, if it has a patrol group.
pub fn town_patrol_point<H: UhHost + ?Sized>(h: &mut H, unit: u32, site: u64) -> Option<u32> {
    if site == 0 {
        return None;
    }
    h.nearest_town_point(unit, site)
}

/// `ee_units_host_unit_add_build_target`: the target to the unit's build targets; no smart task after it.
pub fn unit_add_build_target<H: UhHost + ?Sized>(h: &mut H, unit: u32, target: u32) {
    h.add_build_target(unit, target);
    h.set_shift_queued(unit);
}

/// `ee_units_host_unit_order_repair`: the repair ordered, the unit idle.
pub fn unit_order_repair<H: UhHost + ?Sized>(h: &mut H, unit: u32, target: u32) {
    h.order_repair(unit, target);
    h.start_linked_action(unit, 5000);
    h.linked_action_changed(unit);
}

/// `ee_units_host_unit_start_action`
pub fn unit_start_action<H: UhHost + ?Sized>(h: &mut H, unit: u32, action: i32) {
    h.start_unit_action(unit, i64::from(action));
    h.unit_action_changed(unit);
}

/// `ee_units_host_patrol_new_lone`: a lone patrol group with the point, registered with the player.
pub fn patrol_new_lone<H: UhHost + ?Sized>(h: &mut H, player: u64, x: f32, y: f32) {
    let (group, player_id) = h.pg_new(player);
    h.pg_add_point(group, x, y, player_id);
    h.add_patrol_group(player, group);
    h.pg_dereference(group);
}

/// `ee_units_host_goal_patrol_add_point`: the point added to a new patrol goal's route, the route registered.
pub fn goal_patrol_add_point<H: UhHost + ?Sized>(h: &mut H, goal: u64, x: f32, y: f32, player: u64) {
    let group = h.goal_patrol_group(goal);
    let player_id = h.player_id(player);
    h.pg_add_point(group, x, y, player_id);
    let group = h.goal_patrol_group(goal);
    h.add_patrol_group(player, group);
}

/// `ee_units_host_path_to_point` (EEMPathTo's point): a point off the map to the closest tile's centre; a tile under a
/// building the first unit cannot pass to the building's nearest footprint tile; the height the final tile's (at
/// least 0). Returns (x, y, z).
pub fn path_to_point<H: UhHost + ?Sized>(h: &mut H, first: u32, x: f32, y: f32) -> (f32, f32, f32) {
    let (mut px, mut py) = (x, y);
    let mut tx = px as i32;
    let mut ty = py as i32;
    let mut tile = h.map_tile(i64::from(tx), i64::from(ty));
    if tile == 0 {
        (tile, tx, ty) = h.closest_tile([tx, ty]);
        px = tx as f32 + 0.5;
        py = ty as f32 + 0.5;
    }
    for unit in h.snapshot_units(tile) {
        if h.unit_blocks(first, unit) {
            [tx, ty] = h.nearest_footprint(first, unit, [tx, ty]);
            tile = h.map_tile(i64::from(tx), i64::from(ty));
            if tile != 0 {
                px = tx as f32 + 0.5;
                py = ty as f32 + 0.5;
                break;
            }
            tx = px as i32;
            ty = py as i32;
            tile = h.map_tile(i64::from(tx), i64::from(ty));
        }
    }
    let height = h.tile_height(tile);
    (px, py, if height >= 0.0 { height } else { 0.0 })
}

/// Plan paid wall foundations in build order. The caller owns this list across callbacks.
pub fn wall_plan<H: UhHost + ?Sized>(
    h: &mut H,
    player: u64,
    technology: i32,
    start: (f32, f32),
    end: (f32, f32),
) -> Vec<u64> {
    let class = h.tech_class(player, i64::from(technology));
    h.plan_wall(start, end, class, player)
}

/// Resolve the network ID after any local replant input has been submitted.
#[cfg(not(test))]
pub(super) fn building_id<H: UhHost + ?Sized>(h: &mut H, building: u64) -> u32 {
    if building != 0 {
        h.object_id(building)
    } else {
        NONE
    }
}

/// `ee_units_host_free_farms`: `EEFindFreeFarm` from ring 1 until it finds none (none for a unit no id resolves).
pub fn free_farms<H: UhHost + ?Sized>(h: &mut H, unit: u32, out: &mut Vec<u32>) {
    out.clear();
    let complex = h.resolve_unit(unit);
    if complex == 0 {
        return;
    }
    let mut ring = 1;
    loop {
        let farm = h.find_free_farm(complex, &mut ring);
        if farm == 0 {
            break;
        }
        out.push(h.object_id(farm));
    }
}

/// `ee_units_host_sort_farms`: the farms sorted by `EESortFarms` (unchanged when one is not known): MSVC's
/// `std::sort` of the complex units with [`farm_order`] around (x, y), ties in its order.
pub fn sort_farms<H: UhHost + ?Sized>(h: &mut H, farms: &mut [u32], x: i64, y: i64, greater: bool) {
    let mut keyed = Vec::with_capacity(farms.len());
    for &farm in farms.iter() {
        let unit = h.resolve_unit(farm);
        if unit == 0 {
            return;
        }
        keyed.push((unit, h.farm_key(unit)));
    }
    let (cx, cy) = (x as i32, y as i32);
    crate::units::msvc_sort::sort_by(&mut keyed, |a, b| farm_order(cx, cy, &a.1, &b.1, greater));
    for (farm, (unit, _)) in farms.iter_mut().zip(keyed) {
        *farm = h.object_id(unit);
    }
}

/// The complex units of ids (`ComplexOf`).
fn units_in<H: UhHost + ?Sized>(h: &mut H, units: &[u32]) -> Vec<u64> {
    units.iter().map(|&unit| h.resolve_unit(unit)).collect()
}

/// The ids of complex units.
fn ids_of<H: UhHost + ?Sized>(h: &mut H, units: &[u64]) -> Vec<u32> {
    units.iter().map(|&unit| h.object_id(unit)).collect()
}

/// A gather goal points at a resource part. Farm orders need the complex owner's saved unit ID.
pub(super) fn farm_id(world: &crate::World, resource: u64) -> u32 {
    let Some(part) = world.units().get_by_handle(resource) else { return NONE };
    if part
        .unit
        .mUnitClass
        .and_then(|class| world.class(class))
        .is_none_or(|class| class.fields.mUnitType != UNIT_TYPE_FARM)
    {
        return NONE;
    }
    part.unit.mComplexUnit.and_then(|id| world.units().get(id)).map_or(NONE, |unit| unit.rts.mUnitID)
}

/// `ee_units_host_farm_drop_sites`: `EEGetFarmDropSites`' sites (ids) and whether it found one.
pub fn farm_drop_sites<H: UhHost + ?Sized>(h: &mut H, farm: u32, out: &mut Vec<u32>) -> bool {
    out.clear();
    let complex = h.resolve_unit(farm);
    let (found, sites) = h.farm_drop_sites(complex);
    out.extend(sites.into_iter().map(|site| h.object_id(site)));
    found
}

/// `ee_units_host_calamity_of`: the technology's calamity class (EEMCastCalamity), its enum and cast-by-all flag.
pub fn calamity_of<H: UhHost + ?Sized>(h: &mut H, player: u64, technology: i32) -> (u64, i32, bool) {
    h.technology_calamity(player, technology).map_or((0, 0, false), |c| (c.handle, c.kind, c.cast_by_all))
}

/// `ee_units_host_calamity_can_cast_at`: `CanCastAt` with the check (the location its unused out-value).
pub fn calamity_can_cast_at<H: UhHost + ?Sized>(h: &mut H, class: u64, unit: u32, x: i32, y: i32, target: u32) -> i32 {
    h.can_cast_at(unit, class, [x, y], target)
}

/// Delivered goods use the live RTS registry, while the amount carried by
/// a non-farm worker comes from the refreshed store record.
pub(super) fn accepts_delivery(world: &crate::World, carrier: u64, site: u64, check_load: Option<u32>) -> bool {
    if carrier == 0 || site == 0 {
        return false;
    }
    if check_load.is_some_and(|id| world.unit_record(id).is_none_or(|record| record.resource_amount <= 0)) {
        return false;
    }
    let resource = |handle| world.units().get_by_handle(handle).map_or(0, |u| u.unit.mResourceType);
    let have = resource(site);
    have == 1 || have == resource(carrier)
}

pub(super) fn target_class(class: crate::world::ClassView<'_>) -> crate::combat::leaves::EeCombatTargetableIn {
    crate::combat::leaves::EeCombatTargetableIn {
        category: class.category() as i32,
        unit_type: class.unit_type() as u32,
        can_be_attacked: i32::from(!class.unit_class().fields.mIsFlare),
        ..Default::default()
    }
}

pub(crate) fn targetable_input(
    world: &crate::World,
    attacker: u64,
    class: crate::world::ClassView<'_>,
) -> crate::combat::leaves::EeCombatTargetableIn {
    use crate::combat::leaves;
    let mut input = target_class(class);
    input.attacker = i32::from(attacker != 0);
    if let Some(unit) = crate::world::UnitView::from_world_handle(world, attacker) {
        let ac = unit.class_in(world).expect("an attacker has a class");
        input.ammo_type = ac.unit_class().fields.mAmmoType;
        input.land_building = i32::from(crate::units::cls_dispatch::is_land_building(ac.category() as usize));
        input.computer = i32::from(unit.player_in(world).is_some_and(|p| p.has_computer_player()));
        if input.ammo_type == leaves::AMMO_ANTI_AIR && input.can_be_attacked != 0 {
            input.anti_air_damage = world.unit_classes().damage_factor(class.family() as i32, input.ammo_type);
        }
    }
    input
}

/// The ghost belongs to the live registry entry. The target class follows
/// UnitView::of's saved index and store fallback, even across reload.
pub(super) fn rally_targetable(world: &crate::World, id: u32, live: u64, seen: bool) -> bool {
    if id == u32::MAX || (!seen && !unit_ghost_seen(world, live as usize)) {
        return false;
    }
    let key = crate::world::unit::UnitKey::SavedOrLegacy(crate::ids::SavedUnitId::new(id));
    let Some((_, unit)) = key.resolve(world) else {
        return false;
    };
    unit.unit
        .mUnitClass
        .and_then(|c| crate::world::ClassView::from_world(world, c))
        .is_some_and(|class| crate::combat::leaves::targetable(&targetable_input(world, 0, class)))
}

/// Look up the unit, tile and images in one World, ignoring any retired image IDs.
pub(super) fn unit_ghost_seen(w: &crate::World, handle: usize) -> bool {
    let Some(unit) = w.units().get_by_handle(handle as u64) else { return false };
    let Some(tile) = unit.rts.mTile.and_then(|pos| w.map()?.tile_at_pos(pos)) else { return false };
    tile.doppelgangers().iter().any(|&id| w.doppelganger(id).is_some_and(|d| d.base.mUnit.raw() == handle))
}

/// `ee_units_host_garrison_rally_load` (EEMSetRallyGoal's garrison): a new load goal the garrison takes when it is
/// valid; its clone (none when not valid).
pub fn garrison_rally_load<H: UhHost + ?Sized>(h: &mut H, garrison: u32) -> u64 {
    let container = h.resolve_unit(garrison);
    let load = h.new_load(GOAL_LOAD_GARRISON, container, &mut Vec::new(), true);
    if !h.load_valid(load) {
        h.delete_goal(load);
        return 0;
    }
    h.set_goal(garrison, load);
    let action = if h.max_velocity(garrison) > 0.0 { ACTION_PREPARE_TO_MOVE } else { ACTION_PICKED_UP_LOADABLE_UNITS };
    h.start_unit_action(garrison, action);
    h.unit_action_changed(garrison);
    h.goal_clone(load)
}

/// `ee_units_host_unit_load_traits`: can garrison, is a transport, moves.
pub fn unit_load_traits<H: UhHost + ?Sized>(h: &mut H, unit: u32) -> u8 {
    let garrison = h.can_garrison(unit);
    let transport = h.is_transport(unit);
    let moves = h.max_velocity(unit) > 0.0;
    (if garrison { EE_UNITS_LOAD_CAN_GARRISON } else { 0 })
        | (if transport { EE_UNITS_LOAD_TRANSPORT } else { 0 })
        | (if moves { EE_UNITS_LOAD_MOVES } else { 0 })
}

/// `ee_units_host_unit_load_goal`: a garrison's `mGoalState`, a transport's `GetLoadGoal()`, when of the kind.
pub fn unit_load_goal<H: UhHost + ?Sized>(h: &mut H, unit: u32, kind: u8) -> u64 {
    let goal = if kind == GOAL_LOAD_GARRISON { h.goal_state(unit) } else { h.load_goal(unit) };
    if goal != 0 && h.goal_kind(goal) != kind {
        return 0;
    }
    goal
}

/// `ee_units_host_load_goal_add_units`
pub fn load_goal_add_units<H: UhHost + ?Sized>(h: &mut H, goal: u64, units: &[u32]) {
    let units = units_in(h, units);
    h.add_load_units(goal, &units);
}

/// `ee_units_host_load_goal_new`: `EEUGRust::NewLoad` (the ids sorted, none twice).
pub fn load_goal_new<H: UhHost + ?Sized>(h: &mut H, kind: u8, carrier: u32, units: &[u32], flag: bool) -> u64 {
    let mut units = units_in(h, units);
    let container = h.resolve_unit(carrier);
    h.new_load(kind, container, &mut units, flag)
}

/// `ee_units_host_load_goal_fields`: `IsLoadGarrisonValid`, `GetLoadUnitTile`.
pub fn load_goal_fields<H: UhHost + ?Sized>(h: &mut H, goal: u64) -> (bool, i32, i32) {
    let [x, y] = h.load_tile(goal);
    (h.load_valid(goal), x, y)
}

/// `ee_units_host_transport_filter`: `FilterLoadable`; (the units kept, the rejected).
pub fn transport_filter<H: UhHost + ?Sized>(h: &mut H, transport: u32, units: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut kept = units_in(h, units);
    let mut rejected = Vec::new();
    let transport = h.resolve_unit(transport);
    h.filter_loadable(transport, &mut kept, &mut rejected);
    (ids_of(h, &kept), ids_of(h, &rejected))
}

/// `ee_units_host_research_node`: the node's bits (`EE_UNITS_RESEARCH_*`; 0: no node) and kind.
pub fn research_node<H: UhHost + ?Sized>(h: &mut H, player: u64, technology: i32) -> (u8, i32) {
    let Some(node) = h.research_properties(player, technology) else { return (0, 0) };
    let mut bits = EE_UNITS_RESEARCH_FOUND;
    if node.hero {
        bits |= EE_UNITS_RESEARCH_HERO;
    }
    if node.bundeswehr {
        bits |= EE_UNITS_RESEARCH_BUNDESWEHR;
    }
    if node.makes_unit {
        bits |= EE_UNITS_RESEARCH_MAKES_UNIT;
    }
    if h.is_epoch(i64::from(technology)) {
        bits |= EE_UNITS_RESEARCH_EPOCH;
    }
    (bits, node.kind)
}

/// `ee_units_host_hack_create_unit` (the cheat's unit): at the point's ground facing pi, its reload cleared and its
/// power full; the creation sound for the current player.
pub fn hack_create_unit<H: UhHost + ?Sized>(h: &mut H, unit_type: i32, x: f32, y: f32, player_id: i64) {
    let mut transform = ee_base::math::types::GeTransformation::default();
    let point = h.ground_point([x, y]);
    transform.set_orientation(ee_base::math::transform::RotationOrder::Ypr, std::f32::consts::PI, 0.0, 0.0);
    for (row, coordinate) in transform.m.iter_mut().zip(point) {
        row[3] = coordinate;
    }
    let unit = h.create_at(unit_type, player_id as i32, transform.m);
    h.finish_placement(Creation::Unit { kind: unit_type, handle: unit }, player_id);
}

/// `ee_units_host_hack_create_building` (the cheat's building): at its lower left corner, built; its creation sound
/// for the current player.
pub fn hack_create_building<H: UhHost + ?Sized>(
    h: &mut H,
    unit_type: i32,
    x: i64,
    y: i64,
    player_id: i64,
    complete: impl FnOnce(u64),
) {
    let unit = h.create_building(unit_type, player_id as i32, [x as i32, y as i32]);
    if h.has_tile_node(unit) {
        complete(unit);
    }
    h.finish_placement(Creation::Building(unit), player_id);
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;

    /// Unit helpers, patrol groups and unit utilities.
    pub(crate) struct UhGame<'a>(pub(crate) &'a dyn crate::world::game_hooks::GameWorld);

    impl UhGame<'_> {
        pub(super) fn terrain<R>(&self, read: impl FnOnce(&crate::world::Map) -> R) -> R {
            self.0.inspect(|world| read(crate::units::rec::MapSource::Published.select(world).expect("terrain map")))
        }

        pub(in crate::units) fn tile<R>(&self, handle: u64, read: impl FnOnce(&crate::world::Tile) -> R) -> Option<R> {
            self.0.inspect(|world| {
                let map = world.map()?;
                let idx = map.array_index_of_handle(handle)?;
                map.tile_by_array_index(idx as usize).map(read)
            })
        }
    }
    impl UhHost for UhGame<'_> {
        fn technology_calamity(
            &mut self,
            player: u64,
            technology: i32,
        ) -> Option<crate::tech::calamity_class::ClassSnapshot> {
            use crate::units::player::PlayerQuery;
            self.0.inspect(|w| crate::units::tech_cases::TechnologyCalamity(technology).read(w, player))?.1
        }
        fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
            self.tile(tile, crate::world::Tile::unit_snapshot).unwrap_or_default()
        }

        fn mesh_height(&mut self, [x, y]: [f32; 2]) -> f32 {
            self.terrain(|m| m.terrain.mesh_z(x, y))
        }
        fn closest_tile(&mut self, [x, y]: [i32; 2]) -> (u64, i32, i32) {
            self.terrain(|m| crate::terrain::ground::closest_tile_in(m, [x as f32 + 0.5, y as f32 + 0.5, 0.0]))
        }
        fn nearest_footprint(&mut self, first: u32, other: u64, mut tile: [i32; 2]) -> [i32; 2] {
            let [x, y] = &mut tile;
            crate::units::eu_body::game::ee_units_eu_nearest_footprint_tile(self.resolve_unit(first), other, x, y);
            tile
        }
        fn ground_point(&mut self, [x, y]: [f32; 2]) -> [f32; 3] {
            self.terrain(|map| {
                let p =
                    crate::terrain::ground::ground_point(&map.terrain, &ee_base::math::types::Ge3DPoint::new(x, y, 0.));
                [p.x, p.y, p.z]
            })
        }
        fn create_at(&mut self, unit_type: i32, player: i32, transform: [[f32; 4]; 4]) -> u64 {
            crate::units::uck_dispatch::game::create_unit_at(
                crate::units::rec::ClassRef::at(unit_type as usize).unwrap_or(crate::units::rec::ClassRef::Handle(0)),
                0,
                Some(transform),
                i64::from(player),
                0,
            ) as u64
        }
        fn pg_new(&mut self, player: u64) -> (u64, u32) {
            use crate::units::player_native::PlayerMutation;
            self.0.update(|w| crate::units::patrol_group::NewLone(player).apply_in(w))
        }
        fn pg_add_point(&mut self, group: u64, x: f32, y: f32, player: u32) {
            crate::units::patrol_group::game_add_point(group, x, y, player)
        }
        fn pg_dereference(&mut self, group: u64) {
            crate::units::patrol_group::game_dereference(group)
        }
        fn plan_wall(&mut self, start: (f32, f32), end: (f32, f32), class: u64, player: u64) -> Vec<u64> {
            let mut pieces = Vec::new();
            crate::units::uu_ffi::plan_wall(
                start.0,
                start.1,
                end.0,
                end.1,
                class,
                player,
                crate::units::uu_world::WallPlacement::Foundation,
                false,
                &mut pieces,
            );
            pieces
        }
        fn farm_drop_sites(&mut self, farm: u64) -> (bool, Vec<u64>) {
            crate::units::uu_ffi::farm_drop_sites(farm)
        }
        fn farm_key(&mut self, unit: u64) -> FarmKey {
            self.0
                .inspect(|w| {
                    w.units().get_by_handle(unit).map(|u| FarmKey {
                        built: u.complex.mIsBuilt,
                        paid: u.complex.mIsPaidFor,
                        tile_x: u.rts.mTileX,
                        tile_y: u.rts.mTileY,
                    })
                })
                .unwrap_or_default()
        }
        fn new_load(&mut self, kind: u8, container: u64, units: &mut Vec<u64>, arg: bool) -> u64 {
            crate::units::goal_calls::new_load(kind, arg, container, units)
        }
        fn add_load_units(&mut self, goal: u64, units: &[u64]) {
            for &unit in units {
                crate::units::goal_obj::invoke(goal, crate::units::rust_goal::GoalAction::LoadAddUnit, (unit, 0));
            }
        }
        fn filter_loadable(&mut self, transport: u64, units: &mut Vec<u64>, rejected: &mut Vec<u64>) {
            // EEUnitClassOfKind<EE_CLASS_KIND_TRANSPORT>(ComplexOf(a)->mUnitClass)
            let class = self
                .0
                .inspect(|w| {
                    let u = crate::units::rec::unit_in(w, transport)?;
                    let c = w.class(u.unit.mUnitClass?)?;
                    let kinds = crate::units::kinds::class_kinds_of(c.fields.mCategory);
                    (kinds & crate::units::kinds::EE_CLASS_KIND_TRANSPORT != 0).then(|| c.as_handle())
                })
                .unwrap_or(0);
            crate::units::ucn_noted::filter_loadable_list(class, units, transport, rejected);
        }
    }
}

#[cfg(test)]
#[path = "uh_body_tests.rs"]
mod tests;
