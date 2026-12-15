//! The ground and sea classes' unit bodies over their C++ statements (the units' lane, round 7; were
//! EEUnitClassGround.cpp): `AmbientAddToTile`/`AmbientRemoveFromTile`, `ResourceAddToTile`,
//! `ResourceSimpleUnitCreated`, `LandUnitCreated`, `LandCallParatroopPlane` (its path cls_move.rs's, as `PathToward`
//! called it), `NavalUnitCreated`, `NavalHasArrived`, `UpdateResourceUnit`.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_body::*;
use crate::units::uc_create::*;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;
use ee_base::math::um::floor;

const UNIT_TYPE_RADIO_MAN: u32 = 0x2ef;
const UNIT_TYPE_PARATROOPER_PLANE: u32 = 0x2e1;
const ACTION_FLY: u32 = 1006;
const ACTION_RESOURCES_ROTTING: u32 = 6001;
const ACTION_UNIT_ROTTING: u32 = 6002;
const GOAL_LOCATION: u8 = crate::unit_ids::EEUnitGoalKind::kGoalLocation as u8;
/// `3.1415927f` (the paratroop plane's yaw)
const YAW_PI: f32 = std::f32::consts::PI;
/// a slow request's speed (`NavalHasArrived`)
const ARRIVED_SPEED: f32 = 0.05;

/// The position and collision data used to test for arrival.
#[derive(Clone, Copy, Default)]
pub struct Hull {
    pub sinking: bool,
    pub radius: f32,
}

pub trait UcgRust: PathToward {
    fn tile_status(&self, unit: u64) -> ([i32; 2], bool);
    fn tile_membership(&mut self, tile: u64, unit: u64, add: bool);
    fn initialize_health(&mut self, unit: u64);
    fn create_plane(&mut self, class: u64, creator: u64, t: &GeTransformation) -> u64;
    fn carrier_aircraft(&mut self, caller: u64, plane: u64);
    fn unload_goal(&mut self, plane: u64, tile: [i32; 2]) -> u64;
    fn hull(&self, unit: u64) -> Hull;
    fn waypoints(&self, unit: u64) -> (usize, [f32; 3]);
}
pub trait PathToward {
    /// `ee_units_mv_path_toward(unit, from, to, snap)`
    fn path_toward(&mut self, unit: u64, from: [f32; 3], to: [f32; 3], snap: bool);
}

/// Walk the footprint from its own tile, even for a size-zero class.
fn footprint<H: UcHost + UcgRust + ?Sized>(h: &mut H, unit: u64, add: bool, size: i32, [x, y]: [i32; 2]) {
    let (end_x, end_y) = (x.wrapping_add(size), y.wrapping_add(size));
    let tile = h.tile_at([x, y]);
    if tile != 0 {
        h.tile_membership(tile, unit, add);
    }
    for i in x..end_x {
        for j in y..end_y {
            if i == x && j == y {
                continue;
            }
            let tile = h.tile_at([i, j]);
            if tile != 0 {
                h.tile_membership(tile, unit, add);
            }
        }
    }
}

/// `AmbientAddToTile(unit)` (`add`) / `AmbientRemoveFromTile(unit)`: the unit on (off) every map tile of its
/// footprint, its own tile first.
pub fn ambient_tiles<H: UcHost + UcgRust + ?Sized>(h: &mut H, class: u64, unit: u64, add: bool) {
    let size = h.class_profile(class).tile_size;
    let (tile, _) = h.tile_status(unit);
    footprint(h, unit, add, size, tile);
}

/// `ResourceAddToTile(unit)`: the resource on every tile of its footprint (its own tile first), unless it is queued
/// for deletion.
pub fn resource_add<H: UcHost + UcgRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let size = h.class_profile(class).tile_size;
    let (tile, queued) = h.tile_status(unit);
    if !queued {
        footprint(h, unit, true, size, tile);
    }
}

/// `ResourceSimpleUnitCreated(unit)`: a new resource unit with the class's resource type and amount.
pub fn resource_created<H: UcHost + UcgRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    h.initialize_health(unit);
    h.edit_unit(unit, UnitEdit::ResourceFrom(class));
}

/// `LandUnitCreated(unit)`: a new land unit with its class's resource; the radio man's power.
pub fn land_created<H: UcHost + UcgRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    base_unit_created(&mut *h, class, unit);
    h.edit_unit(unit, UnitEdit::ResourceFrom(class));
    if h.unit_type_id(unit) == UNIT_TYPE_RADIO_MAN {
        h.edit_unit(unit, UnitEdit::PowerFromClass);
    }
}

/// The last contiguous tile in the +y direction from the calling unit.
pub(crate) fn approach_tile([x, mut y]: [i32; 2], mut exists: impl FnMut(i32, i32) -> bool) -> [i32; 2] {
    while exists(x, y) {
        y = y.wrapping_add(1);
    }
    [x, y.wrapping_sub(1)]
}

/// `LandCallParatroopPlane(unit)`: a paratroop plane over the last map tile beyond the unit in +y, flying to the
/// unit's goal location to unload its cargo.
pub fn call_paratroop_plane<H: UcHost + UcgRust + ?Sized>(h: &mut H, _class: u64, unit: u64, [x, y]: [i32; 2]) {
    let (plane_class, plane_profile) = h.class_by_type(UNIT_TYPE_PARATROOPER_PLANE);
    let mut t = GeTransformation::IDENTITY;
    t.m[0][3] = x as f32;
    t.m[1][3] = y as f32;
    t.m[2][3] = plane_profile.cruise;
    t.set_orientation(RotationOrder::Ypr, YAW_PI, 0.0, 0.0);
    let plane = h.create_plane(plane_class, unit, &t);
    h.carrier_aircraft(unit, plane);
    h.edit_unit(
        plane,
        UnitEdit::Orientation(ee_base::math::types::GeOrientation { yaw: YAW_PI, pitch: 0.0, roll: 0.0 }),
    );
    let mut target = [0.0f32; 3];
    let goal = h.current_goal(unit);
    h.read_goal_location(goal, &mut target);
    let unload = h.unload_goal(plane, [target[0] as i32, target[1] as i32]);
    h.queue_goal(plane, unload);
    h.edit_unit(plane, UnitEdit::FlightTime(1_000_000));
    let start = [t.m[0][3], t.m[1][3], t.m[2][3]];
    h.path_toward(plane, start, target, true);
    h.start_unit_action(plane, ACTION_FLY);
    h.unit_action_changed(plane);
}

/// `NavalUnitCreated(unit)`: a new ship at sea level (z 0), with the class's resource type and amount.
pub fn naval_created<H: UcHost + UcgRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut t = GeTransformation::IDENTITY;
    h.read_transform(unit, &mut t.m);
    base_unit_created(&mut *h, class, unit);
    t.m[2][3] = 0.0;
    h.apply_transform(unit, &t.m);
    h.edit_unit(unit, UnitEdit::ResourceFrom(class));
}

/// `NavalHasArrived(unit, value)`: whether the ship may stop (already sinking, a slow request, or at the path's end
/// tile with its speed reached).
// the original's `mCollisionRadius < inValue ? false : true` (a NaN arrives)
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn naval_arrived<H: UcHost + UcgRust + ?Sized>(h: &mut H, _class: u64, unit: u64, value: f32) -> bool {
    let hull = h.hull(unit);
    if hull.sinking || value <= ARRIVED_SPEED {
        return true;
    }
    let (count, position) = h.waypoints(unit);
    if h.tile_coords(unit) == [floor(position[0]) as i32, floor(position[1]) as i32]
        && (count > 1
            || hull.radius >= 2.0
            || (h.queued_goal_at(unit, 0, 1).is_some() && {
                let goal = h.current_goal(unit);
                goal != 0 && h.goal_type(goal) == GOAL_LOCATION
            }))
    {
        return !(hull.radius < value);
    }
    false
}

/// `UpdateResourceUnit(unit)`: a fish's orbitals; its resources rot, or a rotting unit counts its time down.
pub fn update_resource_unit<H: UcHost + ?Sized>(h: &mut H, _class: u64, unit: u64) {
    h.advance_orbitals(unit);
    let command = h.unit_command(unit);
    if command == ACTION_RESOURCES_ROTTING {
        h.decay_resources(unit);
    } else if command == ACTION_UNIT_ROTTING {
        h.advance_rot(unit);
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;

    use crate::units::rec;
    use crate::units::uc_body::game::Game;
    use crate::world::UnitView;

    fn with_owner<R>(f: impl FnOnce(&crate::World) -> R) -> R {
        (&crate::astar::world_view::RegisteredWorld as &dyn crate::world::game_hooks::GameWorld).inspect(f)
    }

    pub(crate) fn tile_status_in(w: &crate::World, unit: u64) -> ([i32; 2], bool) {
        UnitView::from_world_handle(w, unit)
            .map(|u| {
                let (x, y) = u.tile_xy();
                ([x as i32, y as i32], u.queued_for_delete())
            })
            .unwrap_or_default()
    }

    pub(crate) fn hull_in(w: &crate::World, unit: u64) -> Hull {
        rec::unit_in(w, unit)
            .map(|u| Hull { sinking: u.complex.mCollisionState == 8, radius: u.complex.mCollisionRadius })
            .unwrap_or_default()
    }

    /// Refcount changes must run after releasing the mutable tile borrow.
    pub(crate) fn tile_membership(tile: u64, unit: u64, add: bool) {
        use crate::units::unit_calls::shims;
        let changed = rec::with_tile_mut(tile, |t| {
            if add {
                t.add_unit_raw(unit);
                true
            } else {
                t.remove_unit_raw(unit)
            }
        })
        .unwrap_or(false);
        if changed && unit != 0 {
            if add {
                shims::reference(unit as usize);
            } else {
                shims::dereference(unit as usize);
            }
        }
    }
    impl UcgRust for Game {
        fn tile_status(&self, unit: u64) -> ([i32; 2], bool) {
            with_owner(|w| tile_status_in(w, unit))
        }
        fn tile_membership(&mut self, tile: u64, unit: u64, add: bool) {
            tile_membership(tile, unit, add)
        }
        fn initialize_health(&mut self, unit: u64) {
            if let Some(max) = with_owner(|w| UnitView::from_world_handle(w, unit)?.stats().map(|s| s.max_hit_points()))
            {
                crate::units::eu_body::game::set_hit_points(unit, max);
            }
        }
        fn create_plane(&mut self, class: u64, creator: u64, t: &GeTransformation) -> u64 {
            let unit = crate::units::uck_dispatch::game::create_unit_at(class, creator, Some(t.m), 0, 0);
            with_owner(|w| rec::complex_handle_in(w, unit as u64))
        }
        fn carrier_aircraft(&mut self, caller: u64, plane: u64) {
            if let Some(id) =
                with_owner(|w| UnitView::from_world_handle(w, caller)?.player_in(w).map(|p| p.id() as i32))
            {
                crate::units::uca_air::carrier_aircraft(&mut crate::units::uc_body::game::Game::default(), plane, id);
            }
        }
        fn unload_goal(&mut self, plane: u64, tile: [i32; 2]) -> u64 {
            crate::units::uc_host_fwd::new_unload(plane, tile)
        }
        fn hull(&self, unit: u64) -> Hull {
            with_owner(|w| hull_in(w, unit))
        }
        fn waypoints(&self, unit: u64) -> (usize, [f32; 3]) {
            crate::units::waypoints::with_list(unit, |l| (l.len(), l.path_start().map(|(p, _)| p).unwrap_or_default()))
                .unwrap_or_default()
        }
    }
    impl PathToward for Game {
        fn path_toward(&mut self, unit: u64, from: [f32; 3], to: [f32; 3], snap: bool) {
            crate::units::cls_move_host::ee_units_mv_path_toward(
                unit,
                from[0],
                from[1],
                from[2],
                to[0],
                to[1],
                to[2],
                u8::from(snap),
            );
        }
    }
}

#[cfg(test)]
#[path = "ucg_ground_tests.rs"]
pub(crate) mod tests;
