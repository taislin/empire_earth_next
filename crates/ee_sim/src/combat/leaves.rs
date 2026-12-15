//! Range, lead position, visibility and drop point calculations.
//! Keep captures at the point of each decision and preserve the original order of
//! float operations, including double-precision square roots.

use crate::combat::decide::{
    drop_point, EeCombatDropIn, DROP_KIND_GOAL, DROP_KIND_MODEL, DROP_KIND_NONE, DROP_KIND_TILE,
};
use crate::combat::reads::{EE_COMBAT_CLASS_MELEE, EE_COMBAT_CLASS_WALL};

use crate::combat::screen::{hit_distance as screen_hit_distance, EeCombatHitDistanceIn};
use crate::combat::walks::EeCombatHandle;
use crate::combat::world::WorldHost;
use crate::combat::{can_reach, range, EeCombatRangeIn, EeCombatReachIn, CONTACT_MARGIN};
use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_base::math::um::{sqrt, um_quadratic};

/// The tags of the captures made here.
const TAG_RANGE: u32 = u32::from_le_bytes(*b"CBRH");
const TAG_REACH: u32 = u32::from_le_bytes(*b"CBRC");

/// The categories and unit types the bodies compare (ee/EEUnitClassIDs.h).
const CATEGORY_PROJECTILE: i32 = 9;
const CATEGORY_BOMB: i32 = 0xb;
const CATEGORY_MISSILE: i32 = 0xc;
const CATEGORY_TORPEDO: i32 = 0x14;
const CATEGORY_GATE: u32 = 0x19;
const TYPE_ROMAN_LEGIONNAIRE: u32 = 0x2dc;
const TYPE_BALLOON_OBSERVATION: u32 = 0x5a;
const TYPE_HURRICANE: u32 = 0xb6;
const TYPE_WAYPOINT: u32 = 0x104;
const TYPE_TANK_OBSTACLE: u32 = 0x148;
const TYPE_VOLCANO: u32 = 0x16e;
const TYPE_X11_PROPHET: u32 = 0x1db;
const TYPE_FLARE2: u32 = 0x1dd;
const TYPE_BALLOON_HOT_AIR: u32 = 0x1ff;
const TYPE_ANTI_MATTER_STORM: u32 = 0x294;
/// the anti-air ammunition (`mAmmoType` 0x3c): its targets by the damage table
pub(crate) const AMMO_ANTI_AIR: i32 = 0x3c;

/// The capture record of a formula (the input's and the output's bytes), as `EECombatCapture` wrote it.
fn capture<H: WorldHost, I: crate::combat::captured::CaptureBytes, O: crate::combat::captured::CaptureBytes>(
    h: &mut H,
    tag: u32,
    input: &I,
    output: &O,
) {
    let first = crate::combat::captured::bytes_of(input);
    let second = crate::combat::captured::bytes_of(output);
    h.capture_bytes(tag, &first, &second);
}

/// `EEGetHitDistanceSquared(unit, target, -10000, -10000)` (the off-map point: from the unit's own position): the
/// host's (the call's unit is the attacker).
fn hit_distance<H: WorldHost>(h: &mut H, target: EeCombatHandle) -> f32 {
    h.hit_distance_squared(target)
}

/// `EEIsInRangeToHit(unit, target)`: within range (a crusader's heal range; half a land building's inner sphere
/// off), on the same continent, and (unless the unit shoots high or over walls) a clear line.
pub fn in_range_to_hit<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) -> bool {
    let mut input = EeCombatRangeIn { range: h.range(unit), ..Default::default() };
    input.crusader = i32::from(h.is_crusader(unit));
    if input.crusader != 0 {
        input.heal_range = h.heal_range(unit);
    }
    input.distance_squared = hit_distance(h, target);
    input.building = i32::from(h.land_building(target));
    if input.building != 0 {
        input.inner_sphere = h.inner_sphere(target);
    }
    let out = range(&input);
    capture(h, TAG_RANGE, &input, &out);
    if out == 0 {
        return false;
    }
    let mut result = !h.other_continent(unit, target);
    if result && !h.shoots_high(unit) && !h.fire_over_walls(unit) {
        result = h.obstruction(unit, target).is_none();
    }
    result
}

/// `EEIsInContactRange(unit, target, distance_squared)`: the two inner spheres (a wall's 1) reach across the
/// distance (the hit distance when it is negative) with the contact margin.
pub fn in_contact_range<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle, distance: f32) -> bool {
    let mut d = distance;
    let mut radius = h.inner_sphere(target);
    if distance < 0.0 {
        d = hit_distance(h, target);
    }
    if h.class_flags(target) & EE_COMBAT_CLASS_WALL != 0 {
        radius = 1.0;
    }
    let input = EeCombatReachIn {
        distance_squared: d,
        radius: h.inner_sphere(unit),
        other_radius: radius,
        scale: CONTACT_MARGIN,
        flag_a: 0,
        flag_b: 0,
    };
    let out = can_reach(&input);
    capture(h, TAG_REACH, &input, &out);
    out != 0
}

/// `EEIsAttackedBy(unit, target)`: the target's complex unit attacks the unit (never for a tower).
pub fn is_attacked_by<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) -> bool {
    if h.is_tower(unit) {
        return false;
    }
    let complex = h.complex_unit(target);
    if complex == 0 || h.goal_kind(complex) as i32 == -1 {
        return false;
    }
    h.has_attack_goal(complex) && h.goal_target(complex) == unit
}

fn translation(t: &GeTransformation) -> Ge3DPoint {
    Ge3DPoint { x: t.x(), y: t.y(), z: t.z() }
}

/// `EEGetLeadPosition(attacker, target, out)`: where the attacker aims at a moving target (more than one waypoint):
/// the intercept point along the target's heading (the quadratic of the two speeds) when it lies on the map, else the
/// target's location. `out` is the caller's point (read by the map test when no root is found, as the original's).
pub fn lead_position<H: WorldHost>(h: &mut H, attacker: EeCombatHandle, target: EeCombatHandle, out: &mut Ge3DPoint) {
    let from = translation(&h.location(attacker));
    let complex = h.complex_unit(target);
    if complex != 0 && attacker != 0 && h.waypoint_count(complex) as i32 > 1 {
        let position = h.position(complex);
        let distance = from.distance_to(position);
        let (speed, target_speed) = h.lead_speeds(attacker, complex);
        let next = h.path_start(complex);
        let (move_x, move_y, move_z) = (next.x - position.x, next.y - position.y, next.z - position.z);
        let (to_x, to_y, to_z) = (from.x - position.x, from.y - position.y, from.z - position.z);
        let to_length = sqrt(to_y * to_y + to_x * to_x + to_z * to_z);
        let dot = move_y * to_y + move_z * to_z + move_x * to_x;
        let cosine = dot / (sqrt(move_z * move_z + move_y * move_y + move_x * move_x) * to_length);
        let qa = if speed != target_speed { speed * speed - target_speed * target_speed } else { 0.0 };
        let mut result = false;
        if let Some((first, second)) = um_quadratic(qa, cosine * target_speed * distance * 2.0, -(distance * distance))
        {
            result = true;
            if first >= 0.0 {
                *out = h.location(complex).apply_point(Ge3DPoint { x: 0.0, y: first * target_speed, z: 0.0 });
            } else if second >= 0.0 {
                *out = h.location(complex).apply_point(Ge3DPoint { x: 0.0, y: second * target_speed, z: 0.0 });
            } else {
                result = false;
            }
        }
        // `U2DPoint<long>((long)x, (long)y)`: truncation
        if !h.has_tile([out.x as i32, out.y as i32]) {
            result = false;
        }
        if result {
            return;
        }
    }
    *out = translation(&h.location(complex));
}

/// `EEGetFiringPosition(attacker, target, out)`: where the attacker stands to fire: where it is when it already
/// reaches (contact for melee, the ballistic reach for a projectile or bomb launcher, else the range to hit), a melee
/// unit's wall spot (else it looks for a new target near the old one), else a tile of the ring at half its range
/// around the target, else the target's position (an unplaced target's tile centre). `out` is the caller's point:
/// the paths that set only part of it (the tile centre, a failed wall spot) leave the rest as it was.
pub fn firing_position<H: WorldHost>(h: &mut H, attacker: EeCombatHandle, target: EeCombatHandle, out: &mut Ge3DPoint) {
    let target_unit = h.complex_unit(target);
    let healer = h.unit_type(attacker) == TYPE_ROMAN_LEGIONNAIRE && h.special_attack(attacker);
    if h.class_flags(attacker) & EE_COMBAT_CLASS_MELEE != 0 && !healer {
        if in_contact_range(h, attacker, target, -1.0) {
            *out = translation(&h.location(attacker));
        } else {
            if !h.wall_spot(attacker, target, out) {
                h.retarget_nearby(attacker, target_unit);
            }
        }
        return;
    }
    let projectile = h.projectile_category(attacker);
    if projectile != u32::MAX && (projectile as i32 == CATEGORY_PROJECTILE || projectile as i32 == CATEGORY_BOMB) {
        let reach = if healer { h.heal_range(attacker) } else { h.range(attacker) };
        let radius = h.inner_sphere(attacker);
        if hit_distance(h, target) <= (radius + reach) * (h.inner_sphere(attacker) + reach) && h.ballistic_hit(target) {
            *out = translation(&h.location(attacker));
            return;
        }
    } else if in_range_to_hit(h, attacker, target) {
        *out = translation(&h.location(attacker));
        return;
    }
    // `(long)mStats->mRange - mTileSize`, at least 0, halved
    let mut range = (h.range(attacker) as i32).wrapping_sub(h.tile_size(target));
    if range < 0 {
        range = 0;
    }
    range /= 2;
    if h.firing_ring(attacker, target, range, out) {
        return;
    }
    if target_unit != 0 {
        *out = h.position(target_unit);
    } else {
        out.x = h.tile_x(target) as f32 + 0.5;
        out.y = h.tile_y(target) as f32 + 0.5;
    }
}

/// `EEGetFiringPosition` (`firing` true) or `EEGetLeadPosition` (false) of `attacker` on `target` over `host`.
pub fn host_attack_position(
    firing: bool,
    attacker: u64,
    target: u64,
    host: &crate::combat::world::EeCombatWorldHost,
    point: &mut [f32; 3],
) {
    let mut world = *host;
    let h = &mut crate::combat::reads::Stored::new(&mut world);
    let mut out = Ge3DPoint { x: point[0], y: point[1], z: point[2] };
    if firing {
        firing_position(h, attacker, target, &mut out);
    } else {
        lead_position(h, attacker, target, &mut out);
    }
    *point = [out.x, out.y, out.z];
}

/// `EEIsSeenBy(unit, player, explored)`: true without a map or for a player that keeps no visibility; never a cloaked
/// enemy; else any tile of a large unit's or a gate's footprint, or the unit's
/// tile, seen (`explored`: explored is enough) by the player.
pub fn is_seen_by<H: WorldHost>(
    h: &mut H,
    unit: EeCombatHandle,
    viewer: Option<EeCombatHandle>,
    explored: bool,
) -> bool {
    let Some(player) = h.tracked_viewer(viewer) else { return true };
    let mut result = true;
    if unit != 0 {
        let complex = h.complex_unit(unit);
        if complex == 0
            || (h.cloakable(complex) && h.cloaked(complex) && {
                let owner = h.unit_player(unit);
                owner != player && {
                    let id = h.player_id(owner);
                    h.is_enemy(player, id)
                }
            })
        {
            result = complex == 0;
        }
    }
    if !result {
        return result;
    }
    if h.tile_size(unit) > 1 || h.category(unit) == CATEGORY_GATE {
        return h.footprint(unit).into_iter().any(|tile| h.sees_tile(player, tile, explored));
    }
    let xy = [h.tile_x(unit), h.tile_y(unit)];
    h.sees_tile(player, xy, explored)
}

/// `EEIsSeenBy(unit, player, explored)` over `host`.
pub fn host_is_seen_by(
    unit: u64,
    player: Option<u64>,
    explored: bool,
    host: &crate::combat::world::EeCombatWorldHost,
) -> bool {
    let mut world = *host;
    let h = &mut crate::combat::reads::Stored::new(&mut world);
    is_seen_by(h, unit, player, explored)
}

// ---- the drop location and the hit distance (R5b.2, fifteenth round)

const TAG_DROP: u32 = u32::from_le_bytes(*b"CBDP");
const TAG_HIT_DISTANCE: u32 = u32::from_le_bytes(*b"CBHD");
/// `kGoalAttackUnit`
const GOAL_ATTACK_UNIT: u32 = 2;

/// CBDP's output: the point, then the target's id (-1: none).
#[repr(C)]
struct DropRecord {
    x: f32,
    y: f32,
    z: f32,
    target: i32,
}

impl crate::combat::captured::CaptureBytes for DropRecord {
    fn write_capture_bytes(&self, out: &mut Vec<u8>) {
        self.x.write_capture_bytes(out);
        self.y.write_capture_bytes(out);
        self.z.write_capture_bytes(out);
        self.target.write_capture_bytes(out);
    }
}

/// `EEFindDropLocation(unit, &target, &point, target_in)`: where a unit's drop or shot lands on `target_in` (its
/// active attack goal's target when 0; without either, its active goal's location): the target model's drop point
/// (lower with an unbuilt unit's health), else the target's tile centre at its height. The target out is 0 when it
/// has neither (the point then 0, 0, 0).
pub fn find_drop_location<H: WorldHost>(
    h: &mut H,
    unit: EeCombatHandle,
    target_in: EeCombatHandle,
) -> (EeCombatHandle, Ge3DPoint) {
    let mut input = EeCombatDropIn::default();
    let mut location = Ge3DPoint::default();
    let mut target = target_in;
    if target == 0 && h.active_goal_kind(unit) != GOAL_ATTACK_UNIT {
        input.kind = DROP_KIND_GOAL;
        location = h.goal_location(unit);
    } else {
        if target == 0 {
            target = h.active_goal_target(unit);
        }
        let complex = h.complex_unit(target);
        if let Some(offset) = (complex != 0).then(|| h.model_offset(target)).flatten() {
            input.kind = DROP_KIND_MODEL;
            input.offset = offset;
            input.scale = h.model_scale(complex);
            input.built = i32::from(h.built(complex));
            input.hit_points = h.hit_points(target);
            input.max_hit_points = h.max_hit_points(target);
            input.transformation = h.location(complex).m;
        } else if let Some(height) = h.tile_height(target) {
            input.kind = DROP_KIND_TILE;
            input.tile_x = h.tile_x(target);
            input.tile_y = h.tile_y(target);
            input.tile_height = height;
        } else {
            input.kind = DROP_KIND_NONE;
            target = 0;
        }
        if input.kind != DROP_KIND_NONE {
            let p = drop_point(&input);
            location = Ge3DPoint { x: p.x, y: p.y, z: p.z };
        }
    }
    let id = if target != 0 { h.unit_id(target) as i32 } else { -1 };
    capture(h, TAG_DROP, &input, &DropRecord { x: location.x, y: location.y, z: location.z, target: id });
    (target, location)
}

/// `EEGetHitDistanceSquared(unit, target, x, y)`: the ground distance squared from the unit's position (or (x, y)
/// when x is not -10000) to where it hits the target: its drop location, a melee unit's the target's position.
pub fn hit_distance_squared<H: WorldHost>(
    h: &mut H,
    unit: EeCombatHandle,
    target: EeCombatHandle,
    x: f32,
    y: f32,
) -> f32 {
    let from = translation(&h.location(unit));
    let to = if h.class_flags(unit) & EE_COMBAT_CLASS_MELEE == 0 {
        find_drop_location(h, unit, target).1
    } else {
        h.hit_position(target)
    };
    let input = EeCombatHitDistanceIn { from: [from.x, from.y, from.z], to: [to.x, to.y, to.z], x, y };
    let distance = screen_hit_distance(&input);
    capture(h, TAG_HIT_DISTANCE, &input, &distance);
    distance
}

/// `EEFindDropLocation` of `unit` on `target` (0: its goal's) over `host`: the target out, the point in `point`.
pub fn host_find_drop_location(
    unit: u64,
    target: u64,
    host: &crate::combat::world::EeCombatWorldHost,
    point: &mut [f32; 3],
) -> u64 {
    let mut world = *host;
    let h = &mut crate::combat::reads::Stored::new(&mut world);
    let (target, location) = find_drop_location(h, unit, target);
    *point = [location.x, location.y, location.z];
    target
}

/// `EEGetHitDistanceSquared(unit, target, x, y)` over `host`.
pub fn host_hit_distance_squared(
    unit: u64,
    target: u64,
    x: f32,
    y: f32,
    host: &crate::combat::world::EeCombatWorldHost,
) -> f32 {
    let mut world = *host;
    let h = &mut crate::combat::reads::Stored::new(&mut world);
    hit_distance_squared(h, unit, target, x, y)
}

/// Class and attacker facts resolved from a single world snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCombatTargetableIn {
    /// an attacker is given; its class's `mAmmoType`, `IsLandBuilding()`, its player's `mComputerPlayer != NULL`
    pub attacker: i32,
    pub ammo_type: i32,
    pub land_building: i32,
    pub computer: i32,
    /// the class's `mCategory`, `mUnitType`, `mFamily`, `CanBeAttacked()`
    pub category: i32,
    pub unit_type: u32,
    pub anti_air_damage: f32,
    pub can_be_attacked: i32,
}

/// `EEUUGetIsUnitClassTargetable(attacker, class)` of a class: anti-air ammunition only what it can damage, any other
/// no shot; never the storms, waypoints, tank obstacles, volcanoes, flares.
pub fn targetable(i: &EeCombatTargetableIn) -> bool {
    if i.attacker != 0 && i.ammo_type == AMMO_ANTI_AIR {
        if i.can_be_attacked == 0 || i.anti_air_damage <= 0.0 {
            return false;
        }
    } else if matches!(i.category, CATEGORY_PROJECTILE | CATEGORY_BOMB | CATEGORY_MISSILE | CATEGORY_TORPEDO) {
        return false;
    }
    let t = i.unit_type;
    if t == TYPE_HURRICANE || t == TYPE_WAYPOINT || t == TYPE_TANK_OBSTACLE || t == TYPE_VOLCANO {
        return false;
    }
    !(t > TYPE_X11_PROPHET && (t <= TYPE_FLARE2 || t == TYPE_ANTI_MATTER_STORM))
}

/// `EECanTargetClass(unit, class)`: targetable, and the balloons only by buildings or computer players.
pub fn can_target_class(i: &EeCombatTargetableIn) -> bool {
    let result = targetable(i);
    if !result || i.attacker == 0 || (i.unit_type != TYPE_BALLOON_OBSERVATION && i.unit_type != TYPE_BALLOON_HOT_AIR) {
        return result;
    }
    i.land_building != 0 || i.computer != 0
}

#[cfg(test)]
#[path = "leaves_tests.rs"]
mod tests;
