//! `EEComplexUnit`'s world bodies over its C++ members (the units' lane, round 7; were EEComplexUnit.cpp): the
//! condition target, the unit swaps, the sight's move, passability, reach and continents, the area tile and the
//! nearest town, the move to a location, growth, the area effects, the squadron goals, the build queue's pop,
//! fanaticism, the held units, contacts and the reference-counted links.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_body::*;
use crate::units::cu_life::*;
use crate::units::cu_records::{Change, ClassField, Field, FloatField, Link, Query};

/// `kUnitCategoryGate`, `kUnitCategoryProjectile`, `kUnitCategoryBomb`
const CATEGORY_GATE: i64 = 0x19;
const CATEGORY_PROJECTILE: i64 = 9;
const CATEGORY_BOMB: i64 = 0xb;
/// `kActionClosed`
const ACTION_CLOSED: i64 = 15001;
/// `kUnitTypeX04TrojanHorse`, the space types that keep their planet, `kUnitTypeSp15SpaceFighter`
const UNIT_TYPE_X04_TROJAN_HORSE: i64 = 0xd1;
const UNIT_TYPE_SPACE_DOCK: i64 = 0x2d8;
const UNIT_TYPE_SPACE_TURRET: i64 = 0x302;
const UNIT_TYPE_ORBITAL_SPACE_STATION: i64 = 0x31f;
const UNIT_TYPE_SP15_SPACE_FIGHTER: i64 = 0x2f6;
/// `kMovementAir`, `kMovementSpace`
const MOVEMENT_AIR: i64 = 1;
const MOVEMENT_SPACE: i64 = 8;
/// the sight's off-map tile
const OFF_MAP: i64 = -10000;
/// the walk and swim animations
const ANIMATION_WALK: i64 = 2;
const ANIMATION_SWIM: i64 = 0xd;

struct S<'h, H: CuHost + ?Sized> {
    h: &'h mut H,
    unit: u64,
}

#[cfg(test)]
fn bits(v: f32) -> i64 {
    i64::from(v.to_bits())
}

/// `GetConditionTarget()`: the last attacker while it still attacks this unit (in reach with a clear line, or a
/// ground attack covering it); otherwise it is forgotten. The attacker or 0.
pub fn condition_target<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> u64 {
    let s = &mut S { h, unit };
    let last = s.h.read_record(s.unit, Query::LastAttacker) as u64;
    if last == 0 {
        return 0;
    }
    let attack = s.h.attack_goal_of(s.unit, last);
    if attack != 0 {
        if s.h.attack_target_is_this(s.unit, attack)
            && s.h.in_reach_of(s.unit, last)
            && (s.h.read_record(s.unit, Query::Class(ClassField::ShootsHigh)) != 0
                || (s.h.read_record(s.unit, Query::FiresOverWalls) != 0)
                || !s.h.line_from_blocked([unit, last]))
        {
            return last;
        }
    } else {
        let ground = s.h.ground_goal_of(s.unit, last);
        if ground != 0 {
            let dx = s.h.location_x(s.unit) - s.h.ground_target(ground, false);
            let dy = s.h.location_y(s.unit) - s.h.ground_target(ground, true);
            let radius = s.h.read_peer(s.unit, last, FloatField::AreaEffect);
            if dx * dx + dy * dy <= radius * radius {
                return last;
            }
        }
    }
    let last = s.h.read_record(s.unit, Query::LastAttacker) as u64;
    if last != 0 {
        s.h.dereference(s.unit, last);
    }
    s.h.write_record(s.unit, Change::Link(Link::LastAttacker, 0));
    s.h.read_record(s.unit, Query::LastAttacker) as u64
}

/// `ReplaceUnit(old, new)`: the old unit in the cargo replaced (references moved, the new one's container this
/// unit), and this unit relinked to the new one if the old one was its previous part.
pub fn replace_unit<H: CuHost + ?Sized>(h: &mut H, unit: u64, old: u64, new: u64) {
    let s = &mut S { h, unit };
    let mut i = s.h.read_record(s.unit, Query::CargoCount) - 1;
    while i >= 0 {
        if s.h.read_record(s.unit, Query::Cargo(i as u32 as usize)) as u64 != old {
            i -= 1;
            continue;
        }
        s.h.cargo_dereference_at(s.unit, i);
        s.h.write_record(s.unit, Change::Link(Link::CargoAt(i as usize), new));
        s.h.reference_other(s.unit, new);
        let container = s.h.read_peer(s.unit, new, Query::Container) as u64;
        if container != unit {
            if container != 0 {
                s.h.dereference(s.unit, container);
            }
            s.h.write_peer(s.unit, new, Change::Link(Link::Container, s.unit));
            s.h.reference_unit(s.unit);
        }
        break;
    }
    if s.h.read_record(s.unit, Query::PreviousPart) as u64 == old {
        s.h.relink_inactive_part(s.unit, new);
    }
}

/// `ReplaceUnits(pairs)`: the replaced units (old -> new) swapped in the goals, the cargo and parts, and the build
/// queue. Each build target uses the first matching pair.
pub fn replace_units<H: CuHost + ?Sized>(h: &mut H, unit: u64, pairs: &[(u64, u64)]) {
    if pairs.is_empty() {
        return;
    }
    let mut i = 0;
    while i < h.goal_queue_count(unit) {
        let mut j = 0;
        while j < h.queue_goal_count(unit, i) {
            let goal = h.queue_goal_at(unit, (i, j));
            for &(old, new) in pairs {
                h.goal_replace(unit, goal, (old, new));
                if h.goal_changed(unit, goal, (i, j)) {
                    break;
                }
            }
            j += 1;
        }
        i += 1;
    }
    if h.read_record(unit, Query::CargoCount) > 0 || h.read_record(unit, Query::Container) != 0 {
        for &(old, new) in pairs {
            replace_unit(h, unit, old, new);
        }
    }
    let mut targets = Vec::new();
    loop {
        let target = pop_build_target(h, unit);
        if target == 0 {
            break;
        }
        targets.push(target);
    }
    for mut target in targets {
        for &(old, new) in pairs {
            if old == target {
                target = new;
                break;
            }
        }
        h.add_build_target_unit(unit, target);
    }
}

/// `SightMoved(old x, old y, new x, new y)`: the line of sight moved from the old tile to the new one (added or
/// removed when either is off the map); the tiles as the original's `unsigned long`s read as `long`s (the off-map
/// tile is -10000).
pub fn sight_moved<H: CuHost + ?Sized>(h: &mut H, unit: u64, ox: i64, oy: i64, nx: i64, ny: i64) {
    let s = &mut S { h, unit };
    let large = s.h.read_record(s.unit, Query::Class(ClassField::TileSize)) > 1;
    if !s.h.sight_ready(s.unit) {
        return;
    }
    if ox == OFF_MAP {
        s.h.sight_on(s.unit, (nx, ny));
        return;
    }
    if nx != OFF_MAP {
        if s.h.read_record(s.unit, Query::HitPoints) > 0 {
            let offset = if !large {
                0.5
            } else {
                s.h.read_record(s.unit, Query::Class(ClassField::TileSize)) as i32 as f32 * 0.5
            };
            let at = |v: i64| v as i32 as f32 + offset;
            let mut f = [at(ox), at(oy), at(nx), at(ny)];
            s.h.move_sight_circle(unit, &mut f);
            return;
        }
        s.h.sight_on(s.unit, (nx, ny));
    }
    s.h.sight_off(s.unit, (ox, oy));
}

/// `IsPassableBy(other)`: whether a unit may pass this gate (closed and locked rules, the Trojan horse) or tile
/// blocker.
pub(super) fn is_passable_by(
    world: &crate::World,
    unit: &crate::world::Unit,
    class: Option<&crate::world::UnitClass>,
    other: u64,
) -> bool {
    let Some(class) = class else { return true };
    if unit.unit.mHitPoints <= 0 {
        return true;
    }
    if i64::from(class.fields.mCategory) != CATEGORY_GATE {
        return !class.fields.mBlocksTile || unit.complex.mIsFoundation;
    }
    let mut carrier = unit;
    while let Some(previous) = carrier.complex.mPreviousPart.and_then(|id| world.units().get(id)) {
        carrier = previous;
    }
    if carrier.complex.mIsDisabled && !matches!(carrier.complex.mDisabledReason, 0x1a | 0x1c) {
        return false;
    }
    let handle = unit.as_handle();
    if super::uu_cases::View(world).gate_side_part(handle) {
        return false;
    }
    let command = crate::world::UnitView::from_world_handle(world, handle).map_or(0, |u| u.command_type());
    if i64::from(command) != ACTION_CLOSED {
        return true;
    }
    if other == 0 {
        return false;
    }
    if Query::Hostile(other).get(world, handle) != 0 {
        return Query::Class(ClassField::UnitType).get(world, other) == UNIT_TYPE_X04_TROJAN_HORSE;
    }
    !unit.complex.mIsLocked
}

/// `IsOnOtherContinent(x, y)`: out of reach: unreachable for air, else on another planet of a space map.
pub fn is_on_other_continent<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: i64, y: i64) -> bool {
    let s = &mut S { h, unit };
    if s.h.read_record(s.unit, Query::Class(ClassField::Domains)) & MOVEMENT_AIR != 0 {
        return !s.h.can_get_to(s.unit, (x, y));
    }
    s.h.is_space_map(s.unit)
        && s.h.read_record(s.unit, Query::Class(ClassField::Domains)) & MOVEMENT_SPACE == 0
        && s.h.read_record(s.unit, Query::Class(ClassField::UnitType)) != UNIT_TYPE_SPACE_TURRET
        && s.h.continent_non_space(s.unit) != s.h.tile_continent_non_space(x, y)
}

/// `IsOnOtherContinentThan(other)`: whether another unit is on another continent (space docks and turrets by their
/// planet).
pub fn is_on_other_continent_than<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) -> bool {
    let x = h.read_peer(unit, other, Query::TileX);
    let y = h.read_peer(unit, other, Query::TileY);
    if !is_on_other_continent(h, unit, x, y) {
        return false;
    }
    let s = &mut S { h, unit };
    let kind = s.h.read_peer(s.unit, other, Query::Class(ClassField::UnitType));
    if kind == UNIT_TYPE_SPACE_DOCK || kind == UNIT_TYPE_SPACE_TURRET || kind == UNIT_TYPE_ORBITAL_SPACE_STATION {
        let planet = s.h.read_peer(s.unit, other, Query::Planet);
        return i64::from(s.h.continent_non_space(s.unit)) != planet;
    }
    true
}

/// `CanReachTile(x, y)`: whether the unit can attack a tile from where it stands (melee: next to it; ballistic: a
/// clear arc; else in range and on the same continent).
pub fn can_reach_tile<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: i64, y: i64) -> bool {
    if h.read_record(unit, Query::Class(ClassField::IsMelee)) != 0 {
        return is_next_to_tile(h, unit, x, y);
    }
    let projectile = h.read_record(unit, Query::ProjectileClass) as u64;
    if projectile != 0 {
        let category = h.read_record(unit, Query::SelectedClass(projectile, ClassField::Category));
        if category == CATEGORY_PROJECTILE || category == CATEGORY_BOMB {
            // the destination and the position (the C++ statics until units round 14; the pitch is f[0])
            let mut to = [0.0f32; 4];
            h.tile_destination(x, y, &mut to);
            if is_on_other_continent(h, unit, x, y) {
                return false;
            }
            let s = &mut S { h, unit };
            s.h.approach_attach(s.unit);
            let mut from = [0.0f32; 4];
            s.h.get_position(unit, &mut from);
            if !s.h.ballistic_pitch(unit, [from[0], from[1], from[2]], [to[0], to[1], to[2]]) {
                return false;
            }
            if s.h.read_record(s.unit, Query::FiresOverWalls) != 0 {
                return true;
            }
            return !s.h.line_blocked(unit, x, y);
        }
    }
    let range = h.read_record(unit, FloatField::Range);
    let distance = h.distance_squared_to_tile(unit, (x, y));
    if distance > range * range {
        return false;
    }
    !is_on_other_continent(h, unit, x, y)
}

/// `FindAreaTile(land, range)`: the unit's (or its container's) tile, or for a large unit not on a continent of the
/// wanted kind the first tile around it on one. (x, y).
#[cfg(not(test))]
pub fn find_area_tile<H: CuHost + ?Sized>(_: &mut H, unit: u64, land: bool, range: i64) -> (i64, i64) {
    super::eu_body::area_tile(unit, land, range, true)
}

#[cfg(test)]
pub fn find_area_tile<H: CuHost + ?Sized>(h: &mut H, unit: u64, land: bool, range: i64) -> (i64, i64) {
    let s = &mut S { h, unit };
    let mut u = s.h.read_record(s.unit, Query::Container) as u64;
    if u == 0 {
        u = unit;
    }
    let continent = s.h.continent_at(s.unit, u);
    let size = s.h.read_peer(s.unit, u, Query::Class(ClassField::TileSize));
    let mut result = (s.h.read_peer(s.unit, u, Query::TileX), s.h.read_peer(s.unit, u, Query::TileY));
    let flag = u8::from(land);
    if size > 1 && (continent == 0 || s.h.continent_category(s.unit, continent) != flag) {
        let end_x = s.h.read_record(s.unit, Query::TileX) + size + range;
        let end_y = s.h.read_record(s.unit, Query::TileY) + size + range;
        let mut x = s.h.read_record(s.unit, Query::TileX) - range;
        while x < end_x {
            let mut y = s.h.read_record(s.unit, Query::TileY) - range;
            while y < end_y {
                // `(unsigned long)x < gMapWidth`
                if (x as u32 as u64) >= s.h.map_size(s.unit, 0) as u64
                    || (y as u32 as u64) >= s.h.map_size(s.unit, 1) as u64
                {
                    y += 1;
                    continue;
                }
                let id = s.h.continent_id(x, y);
                let other = if id != 0 { s.h.continent_by_id(s.unit, id) } else { 0 };
                if other == 0 || s.h.continent_category(s.unit, other) != flag {
                    y += 1;
                    continue;
                }
                result = (x, y);
                x = end_x;
                break;
            }
            x += 1;
        }
    }
    result
}

/// `FindNearestTown()`: the player's town containing the unit's tile, else the town whose outline is nearest.
pub fn find_nearest_town<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> u64 {
    find_nearest_town_with_capture(h, unit, crate::astar::area_ops::GeometryCapture::TopLevel)
}

pub(super) fn find_nearest_town_with_capture<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    capture: crate::astar::area_ops::GeometryCapture,
) -> u64 {
    h.read_record(unit, NearestTown(capture))
}

#[derive(Clone, Copy)]
struct NearestTown(crate::astar::area_ops::GeometryCapture);

fn closest_town(
    point: crate::astar::hull::EeHullPoint,
    towns: impl IntoIterator<Item = u64>,
    mut outline: impl FnMut(u64) -> Option<crate::astar::hull::EeHullPoint>,
) -> u64 {
    let mut result = 0;
    let mut best = i32::MAX;
    for town in towns {
        let Some(closest) = outline(town) else {
            return town;
        };
        let distance = crate::astar::hull::distance_squared(point, closest);
        if distance < best {
            result = town;
            best = distance;
        }
    }
    result
}

impl super::cu_records::RecordQuery for NearestTown {
    type Value = u64;
    fn resolve(self, world: &crate::World, unit: u64) -> u64 {
        use crate::units::player_lists::PlayerList;
        let Some(unit) = world.units().get_by_handle(unit) else {
            return 0;
        };
        let Some(id) = unit.rts.mPlayer else {
            return 0;
        };
        let owner = world.player(id).or_else(|| world.player_by_handle(world.player_handle(id)));
        let Some(lists) = owner.and_then(|owner| owner.lists.as_deref()) else {
            return 0;
        };
        let point = crate::astar::hull::EeHullPoint::new(unit.rts.mTileX as i32, unit.rts.mTileY as i32);
        closest_town(point, lists[PlayerList::Towns].iter().copied(), |town| {
            crate::astar::area_ops::town_outline(world, town, point, self.0)
        })
    }
    #[cfg(test)]
    fn recorded(self, peer: Option<u64>, mut read: impl FnMut(super::cu_records::Trace, u64, i64) -> i64) -> u64 {
        use crate::astar::hull::EeHullPoint;
        let point = EeHullPoint::new(
            Query::TileX.recorded(peer, &mut read) as i32,
            Query::TileY.recorded(peer, &mut read) as i32,
        );
        let count = Query::TownCount.recorded(peer, &mut read);
        let towns = (0..count).map(|i| Query::TownAt(i as u32 as usize).recorded(peer, &mut read) as u64);
        closest_town(point, towns, |town| {
            crate::astar::world_view::read_world(|w| crate::astar::area_ops::town_outline(w, town, point, self.0))
        })
    }
}

/// `MoveToLocation(x, y, update_tiles)`: the unit to the tile under a point, its contacts, flight height and swim
/// animation refreshed.
pub fn move_to_location<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: f32, y: f32, update: bool) {
    let s = &mut S { h, unit };
    let old_tile = s.h.unit_tile(s.unit);
    let tx = s.h.floor_coordinate(s.unit, x);
    let ty = s.h.floor_coordinate(s.unit, y);
    let moved = (s.h.read_record(s.unit, Query::Collidable) != 0)
        && (i64::from(tx) != s.h.read_record(s.unit, Query::TileX)
            || i64::from(ty) != s.h.read_record(s.unit, Query::TileY));
    s.h.move_to_update(s.unit, update, (tx, ty));
    if moved {
        clear_contacts(s.h, unit);
        crate::units::cu_body::find_contacts(s.h, unit);
    }
    if old_tile != s.h.unit_tile(s.unit)
        && s.h.waypoint_count(s.unit) != 0
        && (s.h.read_record(s.unit, Query::Class(ClassField::Domains)) & MOVEMENT_AIR != 0
            || s.h.read_record(s.unit, Query::Class(ClassField::UnitType)) == UNIT_TYPE_SP15_SPACE_FIGHTER)
    {
        // the original's local point (units round 14: the body's floats, was a C++ scratch static)
        let mut point = [0.0f32; 4];
        s.h.next_waypoint_point(s.unit, &mut point);
        s.h.set_height_at_point(unit, [point[0], point[1], point[2]]);
    }
    if !s.h.has_swim_animation(s.unit) {
        return;
    }
    if !s.h.is_swimming(s.unit) && s.h.read_record(s.unit, Query::Animation) == ANIMATION_WALK {
        s.h.set_animation_state(s.unit, ANIMATION_SWIM);
    } else if s.h.is_swimming(s.unit) && s.h.read_record(s.unit, Query::Animation) == ANIMATION_SWIM {
        s.h.set_animation_state(s.unit, ANIMATION_WALK);
    }
}

/// `SetGrowth(scale)`: the growth scale, scaling the model and the collision radius (at least 0.05).
#[cfg(not(test))]
pub fn set_growth<H: CuHost + ?Sized>(_h: &mut H, unit: u64, scale: f32) {
    super::step::UnitStep::live(unit, |step| step.grow(scale));
}

impl super::step::UnitStep<'_> {
    fn grow(self, scale: f32) {
        use super::cu_records::RecordQuery;
        let Some(id) = self.key else { return };
        if scale == 1. && FloatField::Growth.resolve(self.world, self.handle) == 1. {
            return;
        }
        let model_scale = FloatField::Scale.resolve(self.world, self.handle);
        let sphere = FloatField::InnerSphere.resolve(self.world, self.handle);
        let Some(unit) = self.world.units_mut().get_mut(id) else { return };
        unit.complex.mGrowth = scale;
        if scale >= 1. {
            unit.physical_model.scale = model_scale;
            unit.complex.mCollisionRadius = sphere;
        } else {
            unit.physical_model.scale = model_scale * scale;
            if sphere > 0. {
                let radius = sphere * scale;
                unit.complex.mCollisionRadius = if radius < 0.05 { 0.05 } else { radius };
            }
        }
    }
}

#[cfg(test)]
pub fn set_growth<H: CuHost + ?Sized>(h: &mut H, unit: u64, scale: f32) {
    let s = &mut S { h, unit };
    if scale == 1.0 && s.h.read_record(s.unit, FloatField::Growth) == 1.0 {
        return;
    }
    s.h.write_record(s.unit, Change::Field(Field::Growth(scale)));
    if scale >= 1.0 {
        let model_scale = s.h.read_record(s.unit, FloatField::Scale);
        s.h.edit_unit(unit, crate::units::uc_body::UnitEdit::ModelScale(model_scale));
        let sphere = s.h.read_record(s.unit, FloatField::InnerSphere);
        s.h.write_record(s.unit, Change::Field(Field::CollisionRadius(sphere)));
    } else {
        let model_scale = s.h.read_record(s.unit, FloatField::Scale) * scale;
        s.h.edit_unit(unit, crate::units::uc_body::UnitEdit::ModelScale(model_scale));
        if s.h.read_record(s.unit, FloatField::InnerSphere) > 0.0 {
            let radius = s.h.read_record(s.unit, FloatField::InnerSphere) * s.h.read_record(s.unit, FloatField::Growth);
            s.h.write_record(s.unit, Change::Field(Field::CollisionRadius(radius)));
            if s.h.read_record(s.unit, FloatField::Radius) < 0.05 {
                s.h.write_record(s.unit, Change::Field(Field::CollisionRadius(0.05)));
            }
        }
    }
}

/// One transaction runs until the next effect installation. Never carry
/// an upgrade or a unit reference across the installation callbacks.
fn count_effect(first: bool) -> Change {
    Change::Field(if first { Field::ResetEffectCount } else { Field::CountEffect })
}

fn next_effect(mut step: super::step::UnitStep<'_>, slots: &mut std::ops::Range<usize>) -> Option<AreaTemplate> {
    step.change(count_effect(slots.start == 0));
    let unit = step.world.units().get(step.key?)?;
    let stats = crate::ids::StatsHandle::opt_u64(unit.unit.mStats);
    slots.find_map(|slot| AreaTemplate::read(step.world, stats, slot))
}

/// `MakeAreaEffects()`: the unit's area effects made again from the four templates of its stats.
pub fn make_area_effects<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    h.clear_effects(unit, crate::tech::area_effect::UnitEffectList::Generated);
    let mut slots = 0..4;
    #[cfg(not(test))]
    while let Some(template) = super::step::UnitStep::live(unit, |step| next_effect(step, &mut slots)) {
        h.install_area_effect(unit, template);
    }
    #[cfg(test)]
    loop {
        h.write_record(unit, count_effect(slots.start == 0));
        let Some(template) = slots.find_map(|slot| h.stats_area_template(unit, slot)) else { break };
        h.install_area_effect(unit, template);
    }
}

/// The squadron queues: 1..3, 1..4 with the paratroopers power.
fn last_squadron<H: CuHost + ?Sized>(s: &mut S<'_, H>) -> i64 {
    if s.h.has_paratroopers(s.unit) {
        4
    } else {
        3
    }
}

/// `QueueSquadronGoals(goal, clone)`: the goal (or clones of it) queued on the squadron queues.
pub fn queue_squadron_goals<H: CuHost + ?Sized>(h: &mut H, unit: u64, goal: u64, clone: bool) {
    let s = &mut S { h, unit };
    let last = last_squadron(s);
    for i in 1..=last {
        let g = if !clone && i <= 1 { goal } else { s.h.goal_clone(s.unit, goal) };
        if s.h.queued_goal(s.unit, i) != 0 {
            s.h.queue_goal(s.unit, (g, i));
        } else {
            s.h.set_goal(s.unit, g, (false, i));
        }
    }
}

/// `SetSquadronGoals(goal, clone)`: the squadron queues' goals replaced by the goal or clones of it.
pub fn set_squadron_goals<H: CuHost + ?Sized>(h: &mut H, unit: u64, goal: u64, clone: bool) {
    let last = last_squadron(&mut S { h: &mut *h, unit });
    for i in 1..=last {
        clear_goals(h, unit, i);
        let s = &mut S { h: &mut *h, unit };
        s.h.clear_goal_queue(s.unit, i as usize);
        if !clone && i <= 1 {
            s.h.set_goal(s.unit, goal, (false, i));
        } else {
            let g = s.h.goal_clone(s.unit, goal);
            s.h.set_goal(s.unit, g, (false, i));
        }
    }
}

mod area_collect;

#[cfg(test)]
fn collection<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> Option<area_collect::Collection> {
    use ee_base::math::types::Ge2DPoint;
    let s = &mut S { h, unit };
    let mut radius = 0.0f32;
    let player = s.h.read_record(s.unit, Query::PlayerId);
    if s.h.generated_count(s.unit) == 0 || s.h.read_record(s.unit, Query::Built) == 0 {
        return None;
    }
    let mut k = 0;
    while k < s.h.generated_count(s.unit) {
        let r = s.h.area_effect_radius(s.unit, k);
        if r > radius {
            radius = r;
        }
        k += 1;
    }
    let [x, y] = s.h.effect_origin(unit)?;
    Some(area_collect::Collection { source: unit, radius, point: Ge2DPoint { x, y }, player: player as i32 })
}

/// `ApplyAreaEffects()`: a built unit's area effects applied to the units within its largest effect's radius.
#[cfg(not(test))]
pub fn apply_area_effects<H: CuHost + ?Sized>(_h: &mut H, unit: u64) {
    use crate::units::player_units::UnitQuery;
    let source = UnitQuery::Unit(unit)
        .read(|world, source| {
            let records = &world.shared.areas;
            let (area, count) = area_collect::Collection::read(world, source, records)?;
            Some((area, count, records.clone()))
        })
        .flatten();
    if let Some((area, count, records)) = source {
        area.run(&records, count);
    }
}

/// The first matching effect can grant immunity even if its graphic is zero.
pub(super) fn get_effect<H: CuHost + ?Sized>(h: &mut H, unit: u64, kind: i64) -> Option<usize> {
    let links = h.affecting_effects(unit)?;
    matching_graphic(h, &links, kind)
}

fn matching_graphic(
    h: &mut (impl CuHost + ?Sized),
    links: &crate::tech::area_records::AreaLinks,
    kind: i64,
) -> Option<usize> {
    for &effect in &links.items {
        let (effect_kind, graphic) = h.affecting_template(&links.records, effect);
        if i64::from(effect_kind) == kind {
            return Some(crate::ids::AreaGraphicHandle::opt_raw(graphic));
        }
    }
    None
}

#[cfg(not(test))]
pub fn immunity_graphic(unit: u64) -> Option<usize> {
    immunity_effect(unit).map(|(_, graphic)| graphic)
}

#[cfg(not(test))]
pub(crate) fn immunity_effect(unit: u64) -> Option<(crate::world::effects::Provider, usize)> {
    use crate::tech::{area_effect::UnitEffectList, area_records::AreaLinks};
    let (provider, links) = crate::units::player_units::UnitQuery::Unit(unit).read(|world, handle| {
        let links = AreaLinks::capture(world, handle, UnitEffectList::Affecting)?;
        Some((world.shared.effects, links))
    })??;
    let graphic = matching_graphic(&mut crate::units::cu_body::game::Game::default(), &links, 3)?;
    Some((provider, graphic))
}

/// `PopBuildTarget()`: the citizen's build queue popped until a still-valid unit comes out (0 when it runs out).
pub fn pop_build_target<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> u64 {
    loop {
        #[cfg(not(test))]
        let next = super::step::UnitStep::live(unit, |step| step.pop_target());
        #[cfg(test)]
        let next = (h.read_record(unit, Query::TargetCount) > 0).then(|| {
            let target = h.read_record(unit, Query::BuildTarget(0)) as u64;
            h.write_record(unit, Change::Field(Field::RemoveTarget(0)));
            (target, h.read_peer(unit, target, Query::Valid) != 0)
        });
        let Some((target, valid)) = next else {
            return 0;
        };
        h.dereference(unit, target);
        if valid && target != 0 {
            return target;
        }
    }
}

impl super::step::UnitStep<'_> {
    /// Remove the entry before releasing its holder. Even a stale link must
    /// leave the queue, and popping the last entry keeps the shift flag.
    fn pop_target(self) -> Option<(u64, bool)> {
        let queue = &mut self.world.units_mut().get_mut(self.key?)?.complex.mCitizenBuildQueue;
        if queue.is_empty() {
            return None;
        }
        let target = queue.remove(0).and_then(|id| self.world.units().get(id));
        Some(target.map_or((0, false), |unit| (unit.as_handle(), unit.rts.mIsValid)))
    }
}

/// `GoFanatic()`: the unit fanatic for a while, for a share of its hit points (at least 1 left), tinted.
pub fn go_fanatic<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let s = &mut S { h, unit };
    if s.h.read_record(s.unit, Query::HasCloakTime) != 0 {
        return;
    }
    s.h.start_fanaticism(unit);
    let cost = s.h.fanaticism_cost(s.unit);
    let mut hit_points = ((1.0 - cost) * s.h.read_record(s.unit, Query::HitPoints) as i32 as f32) as i32 as i64;
    if hit_points < 1 {
        hit_points = 1;
    }
    s.h.set_hit_points(s.unit, hit_points);
    s.h.write_record(s.unit, Change::Field(Field::Tinted(true)));
}

/// `CanDelete()`: whether the unit may be deleted (a built unit of the citizen tech's types not with one capitol).
pub fn can_delete<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> bool {
    let s = &mut S { h, unit };
    let mut result = s.h.read_record(s.unit, Query::Deletable) != 0;
    if result && s.h.citizen_tech_has_type(s.unit) {
        result = !((s.h.read_record(s.unit, Query::Built) != 0) && s.h.read_record(s.unit, Query::Capitols) == 1);
    }
    result
}

/// `ReleaseHeld(other)`: a unit removed from those this one holds; whether it was held.
pub fn release_held<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) -> bool {
    let s = &mut S { h, unit };
    let index = s.h.read_record(s.unit, Query::FindHeld(other));
    if index < 0 {
        return false;
    }
    s.h.write_record(s.unit, Change::Field(Field::RemoveHeld(index as usize)));
    s.h.dereference(s.unit, other);
    true
}

/// Resolve exactly one live link before running a destructor. The slot may
/// point to a different unit after the reciprocal reference has been released.
pub(super) struct HeldRelease {
    pub(super) owner: crate::ids::UnitId,
    index: usize,
    target: u64,
    reciprocal: Option<crate::ids::UnitId>,
}

impl HeldRelease {
    pub(super) fn next(
        world: &mut crate::World,
        owner: crate::ids::UnitId,
        before: usize,
        reset: bool,
    ) -> Option<Self> {
        let held = &world.units().get(owner)?.complex.mHeldUnits;
        for (index, &link) in held.iter().take(before).enumerate().rev() {
            let Some((key, target)) = link.and_then(|key| world.units().get(key).map(|unit| (key, unit))) else {
                continue;
            };
            return Some(Self {
                owner,
                index,
                target: target.as_handle(),
                reciprocal: (target.complex.mHolder == Some(owner)).then_some(key),
            });
        }
        let cx = &mut world.units_mut().get_mut(owner)?.complex;
        cx.mHeldUnits.clear();
        if reset {
            super::cu_life::reset_after_release(cx);
        }
        None
    }

    fn clear_holder(&self, world: &mut crate::World) -> u64 {
        if let Some(held) = self.reciprocal.and_then(|id| world.units_mut().get_mut(id)) {
            held.complex.mHolder = None;
        }
        let link =
            world.units().get(self.owner).and_then(|owner| owner.complex.mHeldUnits.get(self.index)).copied().flatten();
        world.units().handle_of_opt(link)
    }

    #[cfg(not(test))]
    pub(super) fn run(mut self, unit: u64, reset: bool) {
        use super::{cu_fwd_view::unit_dereference, step::UnitStep};
        loop {
            if self.reciprocal.is_some() {
                unit_dereference(unit);
                self.target = UnitStep::live(unit, |step| self.clear_holder(step.world));
            }
            if self.target != 0 {
                unit_dereference(self.target);
            }
            let Some(next) = UnitStep::live(unit, |step| Self::next(step.world, self.owner, self.index, reset)) else {
                return;
            };
            self = next;
        }
    }
}

/// `ReleaseHeldUnits()`: every held unit released, those this unit holds detached.
#[cfg(not(test))]
pub fn release_held_units<H: CuHost + ?Sized>(_h: &mut H, unit: u64) {
    let first = super::step::UnitStep::live(unit, |step| HeldRelease::next(step.world, step.key?, usize::MAX, false));
    if let Some(release) = first {
        release.run(unit, false);
    }
}

#[cfg(test)]
pub fn release_held_units<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let s = &mut S { h, unit };
    let mut i = s.h.read_record(s.unit, Query::HeldCount) - 1;
    while i >= 0 {
        if s.h.read_record(s.unit, Query::HeldByUnit(i as usize)) != 0 {
            s.h.held_clear_holder(s.unit, i);
        }
        s.h.held_dereference(s.unit, i);
        i -= 1;
    }
    s.h.write_record(s.unit, Change::Field(Field::ClearHeld));
}

/// The production queue and the citizen's build targets are separate.
/// Only a production reset clears both.
#[derive(Clone, Copy)]
pub enum BuildQueueStep {
    Start,
    ResetProduction,
    RemoveFront,
}

impl crate::units::step::UnitStep<'_> {
    pub(super) fn build_queue(self, step: BuildQueueStep) -> Option<u64> {
        let cx = &mut self.world.units_mut().get_mut(self.key?)?.complex;
        match step {
            BuildQueueStep::Start => {}
            BuildQueueStep::ResetProduction => cx.mBuildQueue.clear(),
            BuildQueueStep::RemoveFront => {
                cx.mCitizenBuildQueue.remove(0);
            }
        }
        let Some(&target) = cx.mCitizenBuildQueue.first() else {
            cx.mHasShiftQueuedBuild = false;
            return None;
        };
        // Even a missing link still occupies a slot that must be removed.
        Some(self.world.units().handle_of_opt(target))
    }
}

/// Release can reenter gameplay. The front stays linked until release returns,
/// then its removal and selection of the next live entry share a borrow.
fn drain_build_targets<H: CuHost + ?Sized>(h: &mut H, unit: u64, mut step: BuildQueueStep) {
    while let Some(target) = h.build_queue(unit, step) {
        h.citizen_front_dereference(unit, target);
        step = BuildQueueStep::RemoveFront;
    }
}

pub fn clear_build_targets<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    drain_build_targets(h, unit, BuildQueueStep::Start);
}

pub(super) fn clear_production<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    drain_build_targets(h, unit, BuildQueueStep::ResetProduction);
}

/// A detached list still owns each peer reference. We can unlink its
/// first reciprocal contact immediately, but releasing either reference
/// may change every later peer, even recursively clearing a pending list.
struct ContactDrain {
    first: u64,
    reciprocal: bool,
    pending: std::vec::IntoIter<u64>,
}

impl ContactDrain {
    fn begin(peers: Vec<u64>, unlink: impl FnOnce(u64) -> bool) -> Option<Self> {
        let mut pending = peers.into_iter();
        let first = pending.find(|&peer| peer != 0)?;
        Some(Self { first, reciprocal: unlink(first), pending })
    }
}

impl crate::units::step::UnitStep<'_> {
    // A handle can remain allocated after its player has removed it from
    // the ID bucket. Check membership immediately before detaching.
    fn detach_loaded_contacts(self, saved_id: u32) -> Option<ContactDrain> {
        if crate::units::uu_cases::world_unit_in(self.world, saved_id) != self.handle {
            return None;
        }
        self.detach_contacts()
    }

    fn detach_contacts(self) -> Option<ContactDrain> {
        let peers = self.world.units_mut().get_mut(self.key?)?.take_contacts();
        ContactDrain::begin(peers, |peer| {
            self.world.units_mut().get_by_handle_mut(peer).is_some_and(|other| other.remove_contact(self.handle))
        })
    }
}

/// `ClearContacts()`: the contact list emptied, this unit removed from each contact's list too.
pub fn clear_contacts<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    #[cfg(not(test))]
    let drain = crate::units::step::UnitStep::live(unit, |step| step.detach_contacts());
    #[cfg(test)]
    let drain = ContactDrain::begin(h.take_contacts(unit), |peer| {
        unit != 0 && h.write_record(peer, Change::Field(Field::RemoveContact(unit)))
    });
    release_contacts(h, unit, drain);
}

#[cfg(not(test))]
pub(super) fn clear_loaded_contacts(unit: u64, saved_id: u32) {
    let drain = crate::units::step::UnitStep::live(unit, |step| step.detach_loaded_contacts(saved_id));
    release_contacts(&mut crate::units::cu_body::game::Game::default(), unit, drain);
}

fn release_contacts(h: &mut (impl CuHost + ?Sized), unit: u64, drain: Option<ContactDrain>) {
    let Some(ContactDrain { first, reciprocal, pending }) = drain else { return };
    if reciprocal {
        h.dereference(first, unit);
    }
    h.dereference(unit, first);
    for peer in pending.filter(|&peer| peer != 0) {
        remove_contact_unit(h, peer, unit);
        h.dereference(unit, peer);
    }
}

/// `RemoveContactUnit(other)`: a unit removed from this unit's contact list.
pub fn remove_contact_unit<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    let s = &mut S { h, unit };
    if other != 0 && s.h.write_record(s.unit, Change::Field(Field::RemoveContact(other))) {
        s.h.dereference(s.unit, other);
    }
}

/// `RemoveAffectingAreaEffects()`: the unit taken out of every area effect acting on it, the list emptied.
pub fn remove_affecting_area_effects<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let s = &mut S { h, unit };
    let mut k = 0;
    while k < s.h.affecting_count(s.unit) {
        s.h.affecting_removed_from(s.unit, k);
        k += 1;
    }
    s.h.clear_effects(unit, crate::tech::area_effect::UnitEffectList::Affecting);
}

/// Each graphic uses its own sentinel. Read the handle and renderer
/// together, destroy outside the arena, then clear the field as before.
#[derive(Clone, Copy)]
pub(super) enum AttachedEffect {
    Heal,
    Fire,
    Conversion,
}

impl AttachedEffect {
    fn handle(self, unit: &crate::world::Unit) -> Option<crate::world::effects::EffectHandle> {
        let c = &unit.complex;
        let (value, empty) = match self {
            Self::Heal => (c.mHealEffect.mValue, u32::MAX),
            Self::Conversion => (c.mConversionEffect.mValue, u32::MAX),
            Self::Fire => (c.mFireEffect.mValue, 0),
        };
        (value != empty).then_some(crate::world::effects::EffectHandle(value))
    }

    pub(super) fn release(self, h: &mut (impl CuHost + ?Sized), unit: u64) {
        #[cfg(not(test))]
        {
            let Some((provider, handle)) = h.read_record(unit, self) else { return };
            provider.destroy(handle);
        }
        #[cfg(test)]
        {
            use super::cu_records::Trace;
            let (query, destroy) = match self {
                Self::Heal => (Query::NoHealEffect, Trace::DestroyHealEffect),
                Self::Conversion => (Query::NoConversion, Trace::DestroyConversionEffect),
                Self::Fire => (Query::FireEffect, Trace::DestroyFireEffect),
            };
            let value = h.read_record(unit, query);
            let active = match self {
                Self::Fire => value as u32 != 0,
                Self::Heal | Self::Conversion => value == 0,
            };
            if !active {
                return;
            }
            h.record(destroy, unit, 0, 0, 0, &mut [0.; 4]);
        }
        let field = match self {
            Self::Heal => Field::ClearHeal,
            Self::Conversion => Field::ClearConversion,
            Self::Fire => Field::ClearFire,
        };
        h.write_record(unit, Change::Field(field));
    }
}

#[cfg(not(test))]
impl super::cu_records::RecordQuery for AttachedEffect {
    type Value = Option<(crate::world::effects::Provider, crate::world::effects::EffectHandle)>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let handle = self.handle(crate::units::rec::unit_in(world, unit)?)?;
        Some((world.shared.effects, handle))
    }
}

/// `ReleaseConversionEffect()`: the conversion graphic effect destroyed, if any.
pub fn release_conversion_effect<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    AttachedEffect::Conversion.release(h, unit);
}

/// `SetHolder(other)`: the unit that holds this one, the references swapped.
pub fn set_holder<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    let s = &mut S { h, unit };
    let holder = s.h.read_record(s.unit, Query::Holder) as u64;
    if holder == other {
        return;
    }
    if holder != 0 {
        s.h.dereference(s.unit, holder);
    }
    s.h.write_record(s.unit, Change::Link(Link::Holder, other));
    s.h.reference_other(s.unit, other);
}

/// `SetMine(other)`: the unit's mine (reference counted).
pub fn set_mine<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    let s = &mut S { h, unit };
    let mine = s.h.read_record(s.unit, Query::Mine) as u64;
    if mine != 0 {
        s.h.dereference(s.unit, mine);
    }
    s.h.write_record(s.unit, Change::Link(Link::Mine, other));
    if other != 0 {
        s.h.reference_other(s.unit, other);
    }
}

/// `SetBlockingUnit(other)` and `SetLastResource(other)`: a reference-counted link (`get`, `set`).
fn set_link<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64, get: Query, set: Link) {
    let old = h.read_record(unit, get) as u64;
    LinkChange { previous: old, next: other, link: set }.apply(h, unit);
}

pub(super) struct LinkChange {
    pub previous: u64,
    pub next: u64,
    pub link: Link,
}

impl LinkChange {
    /// Release may invoke arbitrary unit callbacks, so the link is still live
    /// when the reference is released and each subsequent write resolves anew.
    pub fn apply<H: CuHost + ?Sized>(self, h: &mut H, unit: u64) {
        if self.previous != 0 {
            h.dereference(unit, self.previous);
            h.write_record(unit, Change::Link(self.link, 0));
        }
        if self.next != 0 {
            h.write_record(unit, Change::Link(self.link, self.next));
            h.reference_other(unit, self.next);
        }
    }
}

/// `SetBlockingUnit(other)`: the unit blocking this one (reference counted).
pub fn set_blocking_unit<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    set_link(h, unit, other, Query::Blocking, Link::BlockingUnit);
}

/// `SetLastResource(other)`: the last resource the unit gathered from (reference counted).
pub fn set_last_resource<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    set_link(h, unit, other, Query::LastResource, Link::LastResource);
}

/// `SetHomeBase(base)`: the unit's home base (reference counted).
pub fn set_home_base<H: CuHost + ?Sized>(h: &mut H, unit: u64, base: u64) {
    let s = &mut S { h, unit };
    let old = s.h.read_record(s.unit, Query::HomeBase) as u64;
    if old != 0 {
        s.h.dereference(s.unit, old);
    }
    if base != 0 {
        s.h.reference_other(s.unit, base);
    }
    s.h.write_record(s.unit, Change::Link(Link::HomeBase, base));
}

/// `SetPatrolGroup(group)`: the unit's patrol group (reference counted).
pub fn set_patrol_group<H: CuHost + ?Sized>(h: &mut H, unit: u64, group: u64) {
    let s = &mut S { h, unit };
    let old = s.h.read_record(s.unit, Query::PatrolGroup) as u64;
    if old != 0 {
        s.h.patrol_dereference(s.unit, old);
    }
    s.h.write_record(s.unit, Change::PatrolGroup(group));
}

/// `FindPassenger(id)`: the cargo unit of an id, or 0.
pub fn find_passenger<H: CuHost + ?Sized>(h: &mut H, unit: u64, id: i64) -> u64 {
    h.read_record(unit, Query::Passenger(id)) as u64
}

/// `UnloadCargoByID(id, location)`: the cargo unit of an id unloaded at the location; what `UnloadCargoAt` answers,
/// or 0.
pub fn unload_cargo_by_id<H: CuHost + ?Sized>(h: &mut H, unit: u64, id: i64, location: &[[f32; 4]; 4]) -> u64 {
    let index = h.read_record(unit, Query::PassengerIndex(id));
    if index < 0 {
        0
    } else {
        h.unload_cargo_at_index(unit, index, location)
    }
}

/// The timer and its source stats belong to the same unit generation.
/// Publish the cached table range before the random draw can reenter.
struct Reload {
    random: std::sync::Arc<ee_base::random::RandomStream>,
    owner: Option<crate::ids::UnitId>,
    time: i32,
    limits: (f32, f32),
}

impl Reload {
    fn prepare(
        step: super::step::UnitStep<'_>,
        source: crate::combat::world::ReloadSource,
        range: impl FnOnce() -> (f32, f32),
    ) -> Option<Self> {
        use crate::combat::{store, world::ReloadSource};
        let time = match source {
            ReloadSource::Goal(time) => time,
            _ => {
                let unit = store::unit_of_in(step.world, step.handle).unwrap_or_default();
                source.duration(unit.reload_timer, || {
                    store::stats_of_in(step.world, unit.stats).map_or(0, |stats| stats.reload_time)
                })?
            }
        };
        let limits = *step.world.reload_range.get_or_insert_with(range);
        Some(Self { random: step.world.shared.random.clone(), owner: step.key, time, limits })
    }

    fn draw(self, h: &mut impl CuHost, unit: u64) {
        let (min, max) = self.limits;
        let factor = self.random.generate() * (max - min) + min;
        let timer = h.float_to_long(unit, factor * self.time as f32);
        h.write_record(unit, Change::ReloadTimer { owner: self.owner, timer });
    }
}

#[cfg(not(test))]
pub(crate) fn refresh_reload_timer(unit: u64, source: crate::combat::world::ReloadSource) {
    let mut game = crate::units::cu_body::game::Game::default();
    let draw = super::step::UnitStep::live(unit, |step| Reload::prepare(step, source, || game.reload_range(unit)));
    if let Some(draw) = draw {
        draw.draw(&mut game, unit);
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::units::cu_body::game::Game;
    use std::os::raw::c_void;

    /// `EEComplexUnit::SightMoved(old x, old y, new x, new y)` on `unit` (the tiles as `long`s).
    pub fn ee_units_cu_sight_moved(unit: *mut c_void, ox: i64, oy: i64, nx: i64, ny: i64) {
        sight_moved(&mut Game::default(), unit as usize as u64, ox, oy, nx, ny);
    }
}

#[cfg(test)]
#[path = "cu_world_tests.rs"]
mod tests;
