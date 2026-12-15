//! The reads behind the goals' and shots' hosts (R5b.2, seventh round): `EEUnitClass::FindImpactUnit`,
//! `FacesPoint` with `TurretsFacePoint`, `EEComplexUnit::IsInReach`, `EEUGAttackUnit::IsStillReachable` and
//! `IsGateClosed`, `EEIsEnemyWithinRange`.
//!
//! Each body is the original's statements over a host table of the world's reads ([`QueryHost`], the C++'s
//! `EeCombatQueryHost`): every handle is an `EEUnit*` (a player's: `EEPlayer*`), 0 for none; a read is about the
//! object it names and the call's unit (the host's context: the unit whose read this is, its goal). Reads are made
//! where and when the original makes them (several reach C++ code that records captures of its own). The facing test
//! is plain arithmetic over a record ([`EeCombatFacingIn`]) and its turret parts.

#[cfg(not(test))]
use super::world_views::{inspect_or_global, read_unit_for, write_unit_for};
#[cfg(not(test))]
use crate::world::UnitView;
use std::cell::RefCell;
#[cfg(test)]
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq, PartialOrd, Ord)]
pub(crate) enum Link {
    Player,
    Complex,
    Owner,
    GoalTarget,
    ActiveGoalTarget,
}
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Effect {
    FiringHigh(u64),
    WeaponTag(u64, u32),
    Ignore(u64),
}

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation, GeVector};
use ee_base::math::um::um_arccos;

use crate::combat::cg_query::QueryContext;

use crate::combat::geometry::matrix;
use crate::combat::query_views::QueryReads;
use crate::combat::store::{
    self, EE_COMBAT_STORED_COMPLEX_NONE, EE_COMBAT_STORED_COMPLEX_SELF, EE_COMBAT_STORED_COMPLEX_UNIT,
};
use crate::combat::walks::EeCombatHandle;

pub const EE_COMBAT_CLASS_WALL: u32 = 1;
pub const EE_COMBAT_CLASS_PROJECTILE: u32 = 2;
pub const EE_COMBAT_CLASS_PARATROOPER_BOMBER: u32 = 4;
pub const EE_COMBAT_CLASS_MELEE: u32 = 8;

// the constants the bodies compare with (ee/EEUnitClassIDs.h, ee/EEUnitAction.h, EEUnitClass.cpp)
const TYPE_FLAMING_ARROW: u32 = 0x2d5;
const TYPE_SP15_CAPITAL_SHIP: i32 = 0x2da;
const TYPE_ROMAN_LEGIONNAIRE: u32 = 0x2dc;
const TYPE_PILUM: u32 = 0x2e4;
const TYPE_ICBM: u32 = 0x2ee;
const TYPE_METEOR: u32 = 0x325;
const TYPE_CAPITAL_SHIP_YAMATO: i32 = 0x33c;
const TYPE_RES_FISH: u32 = 0x13b;
const CATEGORY_BUILDING: u32 = 2;
const CATEGORY_PROJECTILE: u32 = 9;
const CATEGORY_BOMB: u32 = 0xb;
const CATEGORY_BUILDING19: u32 = 0x13;
const CATEGORY_MINING_BUILDING: u32 = 0x18;
const CATEGORY_GATE: u32 = 0x19;
const CATEGORY_FORTRESS: u32 = 0x1d;
const ACTION_CLOSED: u32 = 15001;
/// the unit set a hit on which (not the target) makes the launcher fire high
const SET_FIRE_HIGH: i32 = 0x2a;
const LARGE_UNIT_SCALE: f32 = 1.5;
const MIN_CONSTRUCTION_SCALE: f32 = 0.1;
const FACING_TOLERANCE: f32 = 0.043633234;
// the C++'s literal 0.5235988f (kept as written)
#[allow(clippy::approx_constant)]
const SPECIAL_ARC: f32 = 0.5235988;
const FULL_ARC: f32 = 6.2831855;
// the C++'s literal 3.1415927f: the same f32
const PI: f32 = std::f32::consts::PI;

/// The world's reads of the bodies here (`EeCombatQueryHost` over the C++, a mock in the tests).
pub trait QueryHost: QueryReads {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        None
    }
    fn complex_unit(&mut self, object: u64) -> u64;
    fn previous_part(&mut self, object: u64) -> u64;
    fn unit_owner(&mut self, object: u64) -> u64;
    fn goal_target(&mut self, object: u64) -> u64;
    fn unit_player(&mut self, object: u64) -> u64;
    fn previous_on_tile(&mut self, object: u64) -> u64;
    fn next_on_tile(&mut self, object: u64) -> u64;
    fn attack_target(&mut self) -> u64;
    fn active_goal_target(&mut self, object: u64) -> u64;
    fn mark_firing_high(&mut self, object: u64);
    fn set_weapon_tag(&mut self, object: u64, tag: u32);
    fn ignore_target(&mut self, object: u64);
    /// a complex unit's `mPhysicalModel.GetLocation()`.
    fn location(&mut self, object: EeCombatHandle) -> GeTransformation;
    /// a complex unit's location's x, y, z (the location's translation).
    fn position(&mut self, object: EeCombatHandle) -> Ge3DPoint {
        let t = self.location(object);
        Ge3DPoint { x: t.x(), y: t.y(), z: t.z() }
    }
    /// the call's unit's `mPhysicalModel.Intersects(&<candidate>->mPhysicalModel, line, segment, lod, 1, 1, scale)`,
    /// the line set only when `segment` (else the default `GE3DLine`).
    fn intersects(&mut self, candidate: EeCombatHandle, line: &Ge3DLine, segment: bool, lod: u32, scale: f32) -> bool;
    /// the call's unit's `GetNearestFootprintTile(<object>, &x, &y)`.
    fn footprint_tile(&mut self, object: EeCombatHandle) -> (i32, i32);
    /// The unit region under this unit's tile, or None outside the grid.
    fn region_units(&mut self, _unit: EeCombatHandle) -> Option<Vec<EeCombatHandle>> {
        None
    }
}

/// The first part of a part chain (`while (mPreviousPart) ...`).
fn first_part<H: QueryHost>(h: &mut H, mut unit: EeCombatHandle) -> EeCombatHandle {
    loop {
        let previous = h.previous_part(unit);
        if previous == 0 {
            return unit;
        }
        unit = previous;
    }
}

/// The intersection test of a candidate, an unfinished one scaled by its health (a dead one never hit).
fn hits<H: QueryHost>(h: &mut H, candidate: EeCombatHandle, line: &Ge3DLine, segment: bool, lod: u32) -> bool {
    if h.built(candidate) {
        return h.intersects(candidate, line, segment, lod, 1.0);
    }
    // `(float)GetHitPoints() / (float)mMaxHitPoints`
    let hp = h.hit_points(candidate);
    let max = h.max_hit_points(candidate);
    let mut health = hp as f32 / max as f32;
    if health == 0.0 {
        return false;
    }
    if health < MIN_CONSTRUCTION_SCALE {
        health = MIN_CONSTRUCTION_SCALE;
    }
    h.intersects(candidate, line, segment, lod, health)
}

/// `EEUnitClass::FindImpactUnit(unit)`: the unit a shot hits, its attack target first, then its region's units in
/// storage order (walls, enemies); a hit on a fire-high set unit that is not the target makes the launcher fire high.
pub fn impact_unit<H: QueryHost>(h: &mut H, unit: EeCombatHandle) -> EeCombatHandle {
    let position = h.position(unit);
    let goal = Ge3DPoint { x: h.contact_x(unit), y: h.contact_y(unit), z: h.contact_z(unit) };
    let direction = GeVector { x: goal.x - position.x, y: goal.y - position.y, z: goal.z - position.z };
    let scale = h.model_scale(unit);
    let segment = direction.magnitude_squared() > scale * scale;
    let line = Ge3DLine { start: position, direction };
    let attack = h.has_attack_goal(unit);
    let goal_target = if attack { h.goal_target(unit) } else { 0 };
    let mut result: EeCombatHandle = 0;
    if attack && goal_target != 0 {
        let target = h.complex_unit(goal_target);
        if target != 0 && h.has_model(target) {
            // `GETransformation::DistanceSquaredTo` of the two locations: their translations only
            let (from, to) = (h.position(unit), h.position(target));
            let (dz, dy, dx) = (from.z - to.z, from.y - to.y, from.x - to.x);
            let distance = dx * dx + dy * dy + dz * dz;
            let reach = h.stats_scale(unit) + h.stats_scale(target);
            if distance <= reach * reach {
                let lod = if h.stats_scale(target) < LARGE_UNIT_SCALE { 1 } else { 2 };
                if hits(h, target, &line, segment, lod) {
                    result = target;
                }
            }
        }
    }
    if result == 0 {
        let unit_type = h.unit_type(unit);
        if unit_type == TYPE_FLAMING_ARROW || unit_type == TYPE_PILUM || unit_type == TYPE_ICBM {
            return result;
        }
        let Some(region) = h.region_units(unit) else {
            return result;
        };
        let mut i = 0usize;
        while i < region.len() && result == 0 {
            let candidate = region[i];
            i += 1;
            if !h.class_targetable(candidate, false) || candidate == h.unit_owner(unit) {
                continue;
            }
            let flags = h.class_flags(candidate);
            if (flags & EE_COMBAT_CLASS_PARATROOPER_BOMBER != 0 && {
                let owner = h.unit_owner(unit);
                h.class_flags(owner) & EE_COMBAT_CLASS_PARATROOPER_BOMBER != 0
            }) || !h.has_model(candidate)
            {
                continue;
            }
            let lod = if h.stats_scale(candidate) >= LARGE_UNIT_SCALE { 2 } else { 1 };
            if flags & EE_COMBAT_CLASS_WALL != 0 {
                if h.passable(candidate) {
                    continue;
                }
                // the target's first part (none without an attack goal or a complex target)
                let goal_carrier = if attack {
                    let target = h.goal_target(unit);
                    match h.complex_unit(target) {
                        0 => 0,
                        carrier => first_part(h, carrier),
                    }
                } else {
                    0
                };
                let carrier = first_part(h, candidate);
                if goal_carrier != carrier && {
                    let owner = h.unit_owner(unit);
                    h.fire_over_walls(owner) && h.firing_high(owner)
                } {
                    continue;
                }
            } else {
                let player = h.unit_player(candidate);
                let own = h.unit_player(unit);
                if player == own
                    || {
                        let id = h.player_id(player);
                        !h.is_enemy(own, id)
                    }
                    || h.hit_points(candidate) <= 0
                    || flags & EE_COMBAT_CLASS_PROJECTILE != 0
                {
                    continue;
                }
                let category = h.category(candidate);
                if (h.category(unit) != CATEGORY_BOMB
                    && h.unit_type(unit) != TYPE_METEOR
                    && matches!(
                        category,
                        CATEGORY_BUILDING | CATEGORY_BUILDING19 | CATEGORY_MINING_BUILDING | CATEGORY_FORTRESS
                    ))
                    || h.unit_type(candidate) == TYPE_RES_FISH
                {
                    continue;
                }
            }
            if hits(h, candidate, &line, segment, lod) {
                result = candidate;
            }
        }
    }
    if result != 0 && attack {
        let owner = h.unit_owner(unit);
        if owner != 0 && result != h.goal_target(unit) && h.in_unit_set(result, SET_FIRE_HIGH) && !h.firing_high(owner)
        {
            h.mark_firing_high(owner);
        }
    }
    result
}

/// `EEComplexUnit::IsInReach(target)` of `unit`: melee contact, the range test, or a ballistic shot from any weapon
/// tag point (it leaves the point that hit, or the first); a legionnaire's special attack uses its heal range.
pub fn in_reach<H: QueryHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) -> bool {
    let mut range = h.range(unit);
    let mut special = false;
    if h.unit_type(unit) == TYPE_ROMAN_LEGIONNAIRE && h.special_attack(unit) {
        special = true;
        range = h.heal_range(unit);
    }
    if range == 0.0 || h.hit_points(target) <= 0 {
        return false;
    }
    if h.class_flags(unit) & EE_COMBAT_CLASS_MELEE != 0 && !special {
        let distance = h.hit_distance_squared(target);
        return h.in_contact_range(target, distance);
    }
    let projectile = h.projectile_category(unit);
    if projectile == u32::MAX || (projectile != CATEGORY_PROJECTILE && projectile != CATEGORY_BOMB) {
        return h.in_range_to_hit(target);
    }
    let extra = h.collision_radius(unit);
    if !(h.hit_distance_squared(target) <= (extra + range) * (extra + range)) {
        return false;
    }
    let count = h.weapon_tag_count(unit);
    let first = h.weapon_tag(unit);
    let mut index = first;
    loop {
        if h.weapon_tag(unit) != index {
            h.set_weapon_tag(unit, index);
        }
        let result = h.ballistic_hit(target);
        if count <= 1 {
            return result;
        }
        index = index.wrapping_add(1) % count;
        if result || index == first {
            return result;
        }
    }
}

/// `EEUGAttackUnit::IsStillReachable(unit)`: a melee unit must reach the target, any unit find an attack spot, at
/// most 25 path attempts; if not, the unit starts ignoring the target (unless it already does).
pub fn still_reachable<H: QueryHost>(h: &mut H, unit: EeCombatHandle) -> bool {
    let target = h.attack_target();
    let mut result = false;
    if h.class_flags(unit) & EE_COMBAT_CLASS_MELEE == 0 || h.can_reach_unit(target) {
        let complex = h.complex_unit(target);
        result = h.attack_reachable(complex);
        if result {
            result = h.path_attempts(unit) <= 0x19;
            if result {
                return result;
            }
        }
    }
    let complex = h.complex_unit(target);
    if complex != 0 && !h.target_ignored(complex) {
        h.ignore_target(complex);
    }
    result
}

/// `EEUGAttackUnit::IsGateClosed(unit)`: the target is a gate's middle part whose gate is not closed (despite the
/// name).
pub fn gate_closed<H: QueryHost>(h: &mut H) -> bool {
    let target = h.attack_target();
    if h.category(target) != CATEGORY_GATE {
        return false;
    }
    if h.side_part(target) {
        return false;
    }
    let complex = h.complex_unit(target);
    let carrier = first_part(h, complex);
    h.command_type(carrier) != ACTION_CLOSED
}

/// `EEUGHealUnit::IsInRange(healer, target)`: the target's position within the healer class's heal range of the
/// healer's (`EECombatWithinRange` of the squared distance; the range read first, as the original).
pub fn heal_in_range<H: QueryHost>(h: &mut H, healer: EeCombatHandle, target: EeCombatHandle) -> bool {
    let range = h.heal_range(healer);
    let from = h.position(healer);
    let to = h.position(target);
    crate::combat::within_range(from.distance_to_squared(to), range) != 0
}

/// One side of `EEIsEnemyWithinRange`'s walk: whether `candidate` is no enemy in reach (`seen` is the side's first
/// unit's complex unit: the original tests that one's visibility for every candidate).
fn passed_over<H: QueryHost>(
    h: &mut H,
    candidate: EeCombatHandle,
    seen: EeCombatHandle,
    player: EeCombatHandle,
    tile: (i32, i32),
    reach_squared: f32,
) -> bool {
    let other = h.unit_player(candidate);
    if other == player {
        return true;
    }
    let id = h.player_id(other);
    if !h.is_enemy(player, id)
        || h.player_id(other) == 0
        || !h.class_targetable(candidate, true)
        || h.hit_points(candidate) <= 1
        || !h.seen_by_attacker(seen)
    {
        return true;
    }
    let (tx, ty) = h.footprint_tile(candidate);
    let (x, y) = tile;
    let dx = x.wrapping_sub(tx);
    let dy = y.wrapping_sub(ty);
    reach_squared < dy.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(dx)) as f32
}

/// `EEIsEnemyWithinRange(unit)`: an enemy the unit may target within its line of sight, walking the x-sorted tile
/// chain both ways from the unit (only when its search timer has run out).
pub fn enemy_in_range<H: QueryHost>(h: &mut H, unit: EeCombatHandle) -> bool {
    if (h.search_timer(unit)) > 0 {
        return false;
    }
    let x = h.tile_x(unit);
    let y = h.tile_y(unit);
    let player = h.unit_player(unit);
    let reach = h.line_of_sight(unit);
    let outer = (reach + 4.0) * (reach + 4.0);
    let reach_squared = reach * reach;
    let mut forward = h.previous_on_tile(unit);
    let forward_unit = if forward != 0 { h.complex_unit(forward) } else { 0 };
    let mut backward = h.next_on_tile(unit);
    let backward_unit = if backward != 0 { h.complex_unit(backward) } else { 0 };
    let (mut done, mut back_done) = (false, false);
    while !done || !back_done {
        if !done {
            let near = !h.is_dummy_head(forward) && {
                let dx = x.wrapping_sub(h.tile_x(forward));
                dx.wrapping_mul(dx) as f32 <= outer
            };
            if !near {
                done = true;
            } else if passed_over(h, forward, forward_unit, player, (x, y), reach_squared) {
                forward = h.previous_on_tile(forward);
            } else {
                return true;
            }
        }
        if back_done {
            continue;
        }
        if backward == 0 || {
            let dx = (h.tile_x(backward)).wrapping_sub(x);
            outer < dx.wrapping_mul(dx) as f32
        } {
            back_done = true;
        } else if passed_over(h, backward, backward_unit, player, (x, y), reach_squared) {
            backward = h.next_on_tile(backward);
        } else {
            return true;
        }
    }
    false
}

// ---- the facing test

/// `FacesPoint`'s reads (plain): the unit's location, the point, the class's arc, offset and broadside flag, the unit's
/// type and special attack, its model's turret part count and its stats' scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCombatFacingIn {
    /// `mPhysicalModel.GetLocation()` (`mMatrix`, row by row)
    pub location: [f32; 16],
    /// the point's x, y
    pub point: [f32; 2],
    pub use_tolerance: i32,
    /// the class (`this`)'s `mFiringArc`, `mFacingOffset`, `mFiresBroadside`
    pub firing_arc: f32,
    pub facing_offset: f32,
    pub fires_broadside: i32,
    /// the unit's `mUnitClass->GetUnitType()`, `mIsSpecialAttack`
    pub unit_type: i32,
    pub special_attack: i32,
    /// `GetModel()->GetNumParts()` (its `mTurretParts.size()`)
    pub turrets: i32,
    /// `mStats->GetScale()`
    pub scale: f32,
}

/// One turret part: its `mPosition`, the model's `GetTurretPartTransformation(i)`, the unit's `mTurretAngles[i]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCombatTurret {
    pub position: [f32; 3],
    pub transformation: [f32; 16],
    pub angle: f32,
}

/// `EEUnitClass::FacesPoint`: the unit (or its turrets) faces the point within its firing arc (`use_tolerance`) or
/// the fixed tolerance; a broadside ship also counts its opposite side. `turret(i)` reads turret part `i`.
pub fn faces_point(i: &EeCombatFacingIn, turret: impl FnMut(i32) -> EeCombatTurret) -> bool {
    let location = matrix(&i.location);
    let position = Ge3DPoint { x: location.x(), y: location.y(), z: location.z() };
    let mut tolerance = i.firing_arc;
    if (i.unit_type == TYPE_SP15_CAPITAL_SHIP || i.unit_type == TYPE_CAPITAL_SHIP_YAMATO) && i.special_attack != 0 {
        tolerance = SPECIAL_ARC;
    }
    if i.turrets > 0 {
        return turrets_face_point(i, &location, turret);
    }
    if (i.point[0] == position.x && i.point[1] == position.y) || tolerance == FULL_ARC {
        return true;
    }
    let mut direction = GeVector { x: i.point[0] - position.x, y: i.point[1] - position.y, z: 0.0 };
    direction.normalize();
    let mut rotation = GeTransformation::IDENTITY;
    rotation.set_orientation(RotationOrder::Ypr, i.facing_offset, 0.0, 0.0);
    let rotated = rotation.apply_vector(GeVector { x: 0.0, y: 1.0, z: 0.0 });
    let mut forward = location.apply_vector(rotated);
    forward.z = 0.0;
    forward.normalize();
    // the C++'s two tests (a NaN stays NaN, as with clamp)
    let dot = forward.dot(direction).clamp(-1.0, 1.0);
    let angle = um_arccos(dot).abs();
    if i.fires_broadside == 0 {
        if i.use_tolerance != 0 {
            return angle <= tolerance * 0.5;
        }
        return angle <= FACING_TOLERANCE;
    }
    let opposite = (angle - PI).abs();
    if i.use_tolerance != 0 {
        let half = tolerance * 0.5;
        return angle <= half || opposite <= half;
    }
    angle <= FACING_TOLERANCE || opposite <= FACING_TOLERANCE
}

/// `EEUnitClass::TurretsFacePoint`: every turret part faces the point within the class's arc (`use_tolerance`, the
/// arc itself, not the special one) or the fixed tolerance.
fn turrets_face_point(
    i: &EeCombatFacingIn,
    location: &GeTransformation,
    mut turret: impl FnMut(i32) -> EeCombatTurret,
) -> bool {
    let mut result = true;
    for index in 0..i.turrets.max(0) {
        if !result {
            return false;
        }
        let part = turret(index);
        let offset =
            Ge3DPoint { x: i.scale * part.position[0], y: i.scale * part.position[1], z: i.scale * part.position[2] };
        let world = location.apply_point(offset);
        let mut direction = GeVector { x: i.point[0] - world.x, y: i.point[1] - world.y, z: 0.0 };
        direction.normalize();
        let mut rotation = GeTransformation::IDENTITY;
        rotation.set_orientation(RotationOrder::Ypr, part.angle, 0.0, 0.0);
        let rotated = rotation.apply_vector(GeVector { x: 0.0, y: 1.0, z: 0.0 });
        let part_facing = matrix(&part.transformation).apply_vector(rotated);
        let mut facing = location.apply_vector(part_facing);
        facing.z = 0.0;
        facing.normalize();
        let mut dot = facing.z * direction.z + facing.y * direction.y + direction.x * facing.x;
        if dot > 1.0 {
            dot = 1.0;
        } else if !(dot >= -1.0) {
            dot = -1.0;
        }
        let mut angle = um_arccos(dot);
        if !(angle >= 0.0) {
            angle = -angle;
        }
        result = if i.use_tolerance != 0 { !(angle > i.firing_arc * 0.5) } else { !(angle > FACING_TOLERANCE) };
    }
    result
}

// ---- the plain reads from the unit store (R5b.4's ee_units store, step 4 of the combat plan)

/// A host whose plain reads of a unit come from the core lane's unit store ([`crate::store`]: the record of the object,
/// the store's own or, for a unit out of every list, filled from the object) and whose player reads come from the
/// players' tables; the other reads go to the host (and these too when there is no record: no object, or a test's
/// store without it).
pub struct Stored<'a, H: QueryHost> {
    // The first formula input binds this query to its source session.
    pub(super) trace: Option<super::captured::FormulaTrace>,
    #[cfg(test)]
    world: Option<&'a crate::World>,
    pub host: &'a mut H,
}

impl<'a, H: QueryHost> Stored<'a, H> {
    pub fn new(host: &'a mut H) -> Self {
        Stored {
            trace: None,
            host,
            #[cfg(test)]
            world: None,
        }
    }

    #[cfg(test)]
    pub(super) fn with_world(host: &'a mut H, world: &'a crate::World) -> Self {
        Self { host, world: Some(world), trace: None }
    }

    pub(super) fn read_records<R>(&mut self, f: impl FnOnce(&crate::World) -> R) -> R {
        store::read_records(
            self.host.world_owner(),
            #[cfg(test)]
            self.world,
            |w| {
                self.trace.get_or_insert_with(|| super::captured::FormulaTrace::for_session(&w.shared));
                f(w)
            },
        )
    }
}

impl<H: QueryHost> QueryHost for Stored<'_, H> {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        self.host.world_owner()
    }
    fn complex_unit(&mut self, object: u64) -> u64 {
        self.read_records(|w| match store::unit_of_in(w, object)?.complex {
            EE_COMBAT_STORED_COMPLEX_SELF => Some(object),
            EE_COMBAT_STORED_COMPLEX_NONE => Some(0),
            _ => None,
        })
        .unwrap_or_else(|| self.host.complex_unit(object))
    }
    fn previous_part(&mut self, object: u64) -> u64 {
        self.host.previous_part(object)
    }
    fn unit_owner(&mut self, object: u64) -> u64 {
        self.host.unit_owner(object)
    }
    fn goal_target(&mut self, object: u64) -> u64 {
        self.host.goal_target(object)
    }
    fn unit_player(&mut self, object: u64) -> u64 {
        self.read_records(|w| store::unit_of_in(w, object).map(|r| r.player))
            .unwrap_or_else(|| self.host.unit_player(object))
    }
    fn previous_on_tile(&mut self, object: u64) -> u64 {
        self.host.previous_on_tile(object)
    }
    fn next_on_tile(&mut self, object: u64) -> u64 {
        self.host.next_on_tile(object)
    }
    fn attack_target(&mut self) -> u64 {
        self.host.attack_target()
    }
    fn active_goal_target(&mut self, object: u64) -> u64 {
        self.host.active_goal_target(object)
    }
    fn mark_firing_high(&mut self, object: u64) {
        self.host.mark_firing_high(object)
    }
    fn set_weapon_tag(&mut self, object: u64, tag: u32) {
        self.host.set_weapon_tag(object, tag)
    }
    fn ignore_target(&mut self, object: u64) {
        self.host.ignore_target(object)
    }
    fn location(&mut self, object: EeCombatHandle) -> GeTransformation {
        self.host.location(object)
    }
    fn position(&mut self, object: EeCombatHandle) -> Ge3DPoint {
        if let Some(r) = self
            .read_records(|w| store::unit_of_in(w, object))
            .filter(|r| r.object_kind == EE_COMBAT_STORED_COMPLEX_UNIT)
        {
            return Ge3DPoint {
                x: f32::from_bits(r.location[0]),
                y: f32::from_bits(r.location[1]),
                z: f32::from_bits(r.location[2]),
            };
        }
        self.host.position(object)
    }
    fn intersects(&mut self, candidate: EeCombatHandle, line: &Ge3DLine, segment: bool, lod: u32, scale: f32) -> bool {
        self.host.intersects(candidate, line, segment, lod, scale)
    }
    fn footprint_tile(&mut self, object: EeCombatHandle) -> (i32, i32) {
        self.host.footprint_tile(object)
    }
    fn region_units(&mut self, unit: EeCombatHandle) -> Option<Vec<EeCombatHandle>> {
        self.read_records(|w| {
            let table = w.map()?.unit_regions_ref()?;
            let u = w.units().get_by_handle(unit)?;
            let (x, y) = (u.rts.mTileX, u.rts.mTileY);
            let size = table.size();
            table.region(x.wrapping_div(size) as u32, y.wrapping_div(size) as u32).cloned()
        })
        .or_else(|| self.host.region_units(unit))
    }
}

// ---- the C ABI

/// Callback type for [`EeCombatQueryHost::intersects`].
pub type CombatIntersectsFn =
    fn(ctx: Option<&RefCell<QueryContext>>, candidate: u64, line: Option<&[f32; 6]>, lod: u32, scale: f32) -> i32;

/// The internal host of the reads (see [`QueryHost`]; `ctx` is the call's query context).
#[derive(Clone, Copy)]
pub struct EeCombatQueryHost<'a> {
    pub owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
    pub ctx: Option<&'a RefCell<QueryContext>>,
    /// the location's `mMatrix` row by row
    pub location: fn(ctx: Option<&RefCell<QueryContext>>, object: u64) -> [f32; 16],
    /// `line`: start x, y, z, direction x, y, z (None: whole model, not a segment)
    pub intersects: CombatIntersectsFn,
    pub footprint_tile: fn(ctx: Option<&RefCell<QueryContext>>, object: u64) -> [i32; 2],
}

impl QueryHost for EeCombatQueryHost<'_> {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        self.owner
    }
    #[cfg(not(test))]
    fn complex_unit(&mut self, object: u64) -> u64 {
        inspect_or_global(self.owner, |w| {
            UnitView::from_world_handle(w, object).map_or(0, |u| u.complex_unit_handle_in(w))
        })
    }
    #[cfg(test)]
    fn complex_unit(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().complex_unit(object)
    }
    #[cfg(not(test))]
    fn previous_part(&mut self, object: u64) -> u64 {
        inspect_or_global(self.owner, |w| {
            UnitView::from_world_handle(w, object)
                .and_then(|u| u.previous_part_id())
                .and_then(|id| w.units().handle_of(id))
                .unwrap_or(0)
        })
    }
    #[cfg(test)]
    fn previous_part(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().previous_part(object)
    }
    #[cfg(not(test))]
    fn unit_owner(&mut self, object: u64) -> u64 {
        inspect_or_global(self.owner, |w| {
            UnitView::from_world_handle(w, object)
                .and_then(|u| u.owner_id())
                .and_then(|id| w.units().handle_of(id))
                .unwrap_or(0)
        })
    }
    #[cfg(test)]
    fn unit_owner(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().unit_owner(object)
    }
    #[cfg(not(test))]
    fn goal_target(&mut self, object: u64) -> u64 {
        crate::combat::cg_query::shot_target_for(self.owner, object)
    }
    #[cfg(test)]
    fn goal_target(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().goal_target(object)
    }
    #[cfg(not(test))]
    fn unit_player(&mut self, _object: u64) -> u64 {
        0
    }
    #[cfg(test)]
    fn unit_player(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().unit_player(object)
    }
    #[cfg(not(test))]
    fn previous_on_tile(&mut self, object: u64) -> u64 {
        read_unit_for(self.owner, object, |u| u.tile_node.map_or(0, |l| l.prev as u64)).unwrap_or(0)
    }
    #[cfg(test)]
    fn previous_on_tile(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().previous_on_tile(object)
    }
    #[cfg(not(test))]
    fn next_on_tile(&mut self, object: u64) -> u64 {
        read_unit_for(self.owner, object, |u| u.tile_node.map_or(0, |l| l.next as u64)).unwrap_or(0)
    }
    #[cfg(test)]
    fn next_on_tile(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().next_on_tile(object)
    }
    #[cfg(not(test))]
    fn attack_target(&mut self) -> u64 {
        let Some(ctx) = self.ctx else { return 0 };
        let goal = ctx.borrow().goal;
        crate::combat::goal_attack::attack_of_for(self.owner, goal).target
    }
    #[cfg(test)]
    fn attack_target(&mut self) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().attack_target()
    }
    #[cfg(not(test))]
    fn active_goal_target(&mut self, object: u64) -> u64 {
        let goal =
            inspect_or_global(self.owner, |w| UnitView::from_world_handle(w, object).map(|u| u.active_goal_handle()));
        goal.map_or(0, |goal| crate::combat::goal_attack::attack_of_for(self.owner, goal).target)
    }
    #[cfg(test)]
    fn active_goal_target(&mut self, object: u64) -> u64 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().active_goal_target(object)
    }
    #[cfg(not(test))]
    fn mark_firing_high(&mut self, object: u64) {
        write_unit_for(self.owner, object, |u| u.complex.mIsFiringHigh = true);
    }
    #[cfg(test)]
    fn mark_firing_high(&mut self, _object: u64) {}
    #[cfg(not(test))]
    fn set_weapon_tag(&mut self, object: u64, tag: u32) {
        write_unit_for(self.owner, object, |u| u.complex.mWeaponTagPoint = tag);
    }
    #[cfg(test)]
    fn set_weapon_tag(&mut self, _object: u64, _tag: u32) {}
    #[cfg(not(test))]
    fn ignore_target(&mut self, object: u64) {
        if let Some(ctx) = self.ctx {
            let unit = ctx.borrow().unit;
            crate::units::cu_small::ignore_target(&mut crate::units::cu_body::game::Game::default(), unit, object);
        }
    }
    #[cfg(test)]
    fn ignore_target(&mut self, _object: u64) {}
    fn location(&mut self, object: EeCombatHandle) -> GeTransformation {
        #[cfg(not(test))]
        if let Some(owner) = self.owner {
            let m =
                owner.inspect(|w| UnitView::from_world_handle(w, object).map_or([[0.0; 4]; 4], |u| u.transform_in(w)));
            return GeTransformation { m };
        }
        matrix(&(self.location)(self.ctx, object))
    }
    fn intersects(&mut self, candidate: EeCombatHandle, line: &Ge3DLine, segment: bool, lod: u32, scale: f32) -> bool {
        let rows = [line.start.x, line.start.y, line.start.z, line.direction.x, line.direction.y, line.direction.z];
        #[cfg(not(test))]
        if let Some(owner) = self.owner {
            let me = self.ctx.map_or(0, |c| c.borrow().unit);
            return owner.inspect(|w| {
                let (Some(a), Some(b)) = (w.units().get_by_handle(me), w.units().get_by_handle(candidate)) else {
                    return false;
                };
                crate::geom::collision::units_scaled_walk(w.collision(), a, b, segment.then_some(&rows), lod, scale)
            });
        }
        (self.intersects)(self.ctx, candidate, segment.then_some(&rows), lod, scale) != 0
    }
    fn footprint_tile(&mut self, object: EeCombatHandle) -> (i32, i32) {
        let out = (self.footprint_tile)(self.ctx, object);
        (out[0], out[1])
    }
}

/// `FindImpactUnit` of `unit` (an `EEUnit*`): the unit hit, 0 for none.
pub fn host_impact_unit(unit: u64, host: &mut EeCombatQueryHost) -> u64 {
    impact_unit(&mut Stored::new(host), unit)
}

/// `IsInReach` of `unit` on `target`.
pub fn host_in_reach(unit: u64, target: u64, host: &mut EeCombatQueryHost) -> bool {
    in_reach(&mut Stored::new(host), unit, target)
}

/// `IsStillReachable` of `unit` (its attack goal is the host's).
pub fn host_still_reachable(unit: u64, host: &mut EeCombatQueryHost) -> bool {
    still_reachable(&mut Stored::new(host), unit)
}

/// `IsGateClosed` of `unit` (its attack goal is the host's).
pub fn host_gate_closed(host: &mut EeCombatQueryHost) -> bool {
    gate_closed(&mut Stored::new(host))
}

/// `EEUGHealUnit::IsInRange` of `healer` on `target`.
pub fn host_heal_in_range(healer: u64, target: u64, host: &mut EeCombatQueryHost) -> bool {
    heal_in_range(&mut Stored::new(host), healer, target)
}

/// `EEIsEnemyWithinRange` of `unit`.
pub fn host_enemy_in_range(unit: u64, host: &mut EeCombatQueryHost) -> bool {
    enemy_in_range(&mut Stored::new(host), unit)
}

#[cfg(test)]
#[path = "reads_tests.rs"]
mod tests;
