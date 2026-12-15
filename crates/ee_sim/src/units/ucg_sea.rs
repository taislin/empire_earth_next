//! The sea and ambient classes' bodies over their C++ statements (the units' lane, round 9; were
//! EEUnitClassGround.cpp): `AmbientLocationToTile`, `SubmergedNavalGroundLocation`,
//! `SubmergedNavalLocationToTile`, `SubmergedNavalCreateUnitAt`, `SubmergedNavalCreateUnit`,
//! `SubmergedNavalAddToTile`, `SubmergedNavalHasArrived`, `SeaAnimalAdjustPath` and `EEComplexUnit::UpdateWheels`.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_body::*;
use crate::units::ucg_ground::*;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation};
use ee_base::math::um::floor;

const UNIT_TYPE_AMB_CATTAILS_1: i64 = 0x234;
const UNIT_TYPE_RES_DOLPHIN: i64 = 0x295;
const UNIT_TYPE_DOCK: i64 = 0x24;
const UNIT_TYPE_NAVY_YARD: i64 = 0x41;
/// `kBuildingLift` (a building sits just above the ground)
const BUILDING_LIFT: f32 = 0.001;
const GOAL_LOCATION: u8 = crate::unit_ids::EEUnitGoalKind::kGoalLocation as u8;
/// `kSeaAnimalBottomClearance`
const SEA_ANIMAL_BOTTOM_CLEARANCE: f32 = 0.09;
/// `kSeaAnimalMaximumStep`
const SEA_ANIMAL_MAXIMUM_STEP: f32 = 0.48;
/// `kSeaAnimalMinimumDepth`
const SEA_ANIMAL_MINIMUM_DEPTH: f32 = -0.6;
/// `kSeaAnimalMaximumDepthFactor`
const SEA_ANIMAL_MAXIMUM_DEPTH_FACTOR: f32 = 0.81;

/// The unit utilities' Rust these bodies call (as the C++ called it).
pub trait UcgSeaRust {
    fn mesh_z(&mut self, x: f32, y: f32) -> f32;
    fn place(&mut self, unit: u64, at: [f32; 3]);
    fn create_at(&mut self, class: u64, t: GeTransformation, player: i32, foundation: bool, creator: u64) -> u64;
    fn sea_origin(&mut self, unit: u64) -> (f32, std::sync::Arc<ee_base::random::RandomStream>);
    fn random(&mut self, random: &ee_base::random::RandomStream) -> f32 {
        random.generate()
    }
    fn random_range(&mut self, random: &ee_base::random::RandomStream, low: f32, high: f32) -> f32 {
        self.random(random) * (high - low) + low
    }

    /// `ee_units_uu_seabed(0, unit, at)` (its UUTL note is the original call's)
    fn seabed(&mut self, unit: u64, at: [f32; 3]) -> f32;
}

/// `min(a, b)` (windows.h's: `a < b ? a : b`)
fn win_min(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// `theLine.SolveForZ(z, t, point)`: the point where it meets `z`, `point` unchanged when it runs parallel
fn solve_z(line: &Ge3DLine, z: f32, point: &mut Ge3DPoint) {
    if let Some((_, p)) = line.solve_for_z_point(z) {
        *point = p;
    }
}

/// Classes with a cursor projection, in the original LocationToTile precedence.
pub(crate) enum Projection {
    Plane(f32),
    Submerged(f32),
}

impl Projection {
    pub(crate) fn for_class(kinds: u64, unit_type: i64, cruise: f32) -> Option<Self> {
        use super::kinds::*;
        if kinds & (super::uck_dispatch::SURFACE_SHIPS | EE_CLASS_KIND_NAVAL_BUILDING) != 0 {
            Some(Self::Plane(0.0))
        } else if kinds & EE_CLASS_KIND_SPACE_BUILDING != 0 {
            Some(Self::Plane(cruise))
        } else if kinds & EE_CLASS_KIND_AMBIENT != 0 {
            (unit_type == UNIT_TYPE_AMB_CATTAILS_1).then_some(Self::Plane(0.0))
        } else if kinds & EE_CLASS_KIND_SUBMERGED_NAVAL != 0 {
            Some(Self::Submerged(-cruise))
        } else {
            None
        }
    }

    /// Intersect the view line with the chosen plane. Submarines must
    /// also clear the sea floor underneath that first intersection.
    pub(crate) fn tile(
        self,
        mut line: Ge3DLine,
        [x, y, z]: [f32; 3],
        ground: impl FnOnce(&Ge3DPoint) -> f32,
    ) -> [i32; 2] {
        line.start = Ge3DPoint { x, y, z };
        let height = match self {
            Self::Plane(h) | Self::Submerged(h) => h,
        };
        let mut point = Ge3DPoint::default();
        solve_z(&line, height, &mut point);
        if let Self::Submerged(_) = self {
            let bottom = ground(&point);
            if bottom > height {
                solve_z(&line, bottom, &mut point);
            }
        }
        [floor(point.x), floor(point.y)]
    }
}

/// `NavalCitizenCreateUnit(x, y, player, foundation, creator)`: the unit at tile (`x`, `y`) on the water plane.
pub fn naval_citizen_create_unit<H: UcHost + UcgSeaRust + ?Sized>(
    h: &mut H,
    class: u64,
    x: i32,
    y: i32,
    player: i64,
    foundation: bool,
    creator: u64,
) -> u64 {
    let mut t = GeTransformation::IDENTITY;
    t.m[0][3] = x as f32;
    t.m[1][3] = y as f32;
    t.m[2][3] = 0.0;
    h.create_at(class, t, player as i32, foundation, creator)
}

/// `NavalPriestCreateUnitAt(t, player, foundation, creator)`: the unit at `t` on the water plane.
pub fn naval_priest_create_unit_at<H: UcHost + UcgSeaRust + ?Sized>(
    h: &mut H,
    class: u64,
    t: &[[f32; 4]; 4],
    player: i64,
    foundation: bool,
    creator: u64,
) -> u64 {
    let mut t = GeTransformation { m: *t };
    t.m[2][3] = 0.0;
    h.create_at(class, t, player as i32, foundation, creator)
}

/// `BuildingGroundLocation(location)`: docks and navy yards on the water plane, the others just above the ground.
pub fn building_ground_location<H: UcHost + ?Sized>(h: &mut H, class: u64, location: &mut [f32; 3]) {
    let unit_type = h.class_profile(class).unit_type;
    if unit_type == UNIT_TYPE_DOCK || unit_type == UNIT_TYPE_NAVY_YARD {
        location[2] = 0.0;
    } else {
        location[2] += BUILDING_LIFT;
    }
}

/// `SubmergedNavalGroundLocation(location)`: a submarine never goes below the sea floor.
pub fn submerged_ground_location<H: UcgSeaRust + ?Sized>(h: &mut H, location: &mut [f32; 3]) {
    let z = h.mesh_z(location[0], location[1]);
    if z >= location[2] {
        location[2] = z;
    }
}

/// The unit's seabed placement after a creation: `unit->mComplexUnit->SetLocation(position at the seabed's depth)`
fn to_seabed<H: UcHost + UcgSeaRust + ?Sized>(h: &mut H, unit: u64, mut position: [f32; 3]) {
    let complex = h.complex_handle(unit);
    position[2] = h.seabed(complex, position);
    h.place(complex, position);
}

/// `SubmergedNavalCreateUnitAt(t, player, foundation, creator)`: the unit at the grounded point of `t`, then on the
/// seabed.
pub fn submerged_create_unit_at<H: UcHost + UcgSeaRust + ?Sized>(
    h: &mut H,
    class: u64,
    t: &[[f32; 4]; 4],
    player: i64,
    foundation: bool,
    creator: u64,
) -> u64 {
    let mut t = GeTransformation { m: *t };
    let mut position = [t.m[0][3], t.m[1][3], t.m[2][3]];
    h.ground_location(class, &mut position);
    t.m[0][3] = position[0];
    t.m[1][3] = position[1];
    t.m[2][3] = position[2];
    let unit = h.create_at(class, t, player as i32, foundation, creator);
    to_seabed(h, unit, position);
    unit
}

/// `SubmergedNavalCreateUnit(x, y, player, foundation, creator)`: the unit at tile (`x`, `y`)'s grounded height,
/// yaw pi, then on the seabed.
#[allow(clippy::too_many_arguments)]
pub fn submerged_create_unit<H: UcHost + UcgSeaRust + ?Sized>(
    h: &mut H,
    class: u64,
    mut position: [f32; 3],
    player: i64,
    foundation: bool,
    creator: u64,
) -> u64 {
    h.ground_location(class, &mut position);
    let mut t = GeTransformation::IDENTITY;
    t.m[0][3] = position[0];
    t.m[1][3] = position[1];
    t.m[2][3] = position[2];
    t.set_orientation(RotationOrder::Ypr, 2.0 * 1.570_796_4, 0.0, 0.0);
    t.m[3] = [0.0, 0.0, 0.0, 1.0];
    let unit = h.create_at(class, t, player as i32, foundation, creator);
    to_seabed(h, unit, position);
    unit
}

/// `SubmergedNavalAddToTile(unit)`: the unit's complex unit on its map tile.
pub fn submerged_add_to_tile<H: UcHost + UcgRust + ?Sized>(h: &mut H, _class: u64, unit: u64) {
    let complex = h.complex_handle(unit);
    let ([x, y], _) = h.tile_status(unit);
    let tile = h.tile_at([x as i32, y as i32]);
    if tile != 0 {
        h.tile_membership(tile, complex, true);
    }
}

/// `SubmergedNavalHasArrived(unit, value)`: whether the submarine may stop (sinking, at the path's end tile with
/// its speed reached, or slow enough).
// the original's `!(mCollisionRadius < inValue)` (a NaN arrives)
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn submerged_has_arrived<H: UcHost + UcgRust + ?Sized>(h: &mut H, _class: u64, unit: u64, value: f32) -> bool {
    let hull = h.hull(unit);
    if hull.sinking {
        return true;
    }
    let (count, position) = h.waypoints(unit);
    if h.tile_coords(unit) == [floor(position[0]) as i32, floor(position[1]) as i32]
        && (count > 1
            || (h.queued_goal_at(unit, 0, 1).is_some() && {
                let goal = h.current_goal(unit);
                goal != 0 && h.goal_type(goal) == GOAL_LOCATION
            }))
    {
        return !(hull.radius < value);
    }
    value <= 0.05
}

/// `SeaAnimalAdjustPath(unit, path)`: each point's depth, last first: a random depth under the surface over the
/// sea floor, stepped from the last one (a dolphin dives now and then and steps further).
pub fn sea_animal_adjust_path<H: UcHost + UcgSeaRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    path: &mut [[f32; 3]],
) {
    let (mut depth, random) = h.sea_origin(unit);
    let mut surfaced = true;
    for i in (0..path.len()).rev() {
        let ground = h.mesh_z(path[i][0], path[i][1]);
        let mut dive = h.class_profile(class).unit_type == UNIT_TYPE_RES_DOLPHIN;
        if dive {
            dive = i != 0;
            if dive {
                dive = !surfaced;
                if dive {
                    dive = h.random(&random) < 0.35;
                }
            }
        }
        let target = if !dive {
            win_min(SEA_ANIMAL_MINIMUM_DEPTH, h.random_range(&random, 0.1, SEA_ANIMAL_MAXIMUM_DEPTH_FACTOR) * ground)
        } else {
            surfaced = true;
            h.random_range(&random, 0.45, 0.85) * ground
        };
        if surfaced {
            surfaced = false;
        }
        let dolphin = h.class_profile(class).unit_type == UNIT_TYPE_RES_DOLPHIN;
        let step = h.random_range(&random, 0.2, if dolphin { 1.2 } else { SEA_ANIMAL_MAXIMUM_STEP });
        if depth < target {
            depth += step;
        } else {
            depth -= step;
        }
        let limit = if dolphin { -0.1 } else { SEA_ANIMAL_MINIMUM_DEPTH };
        depth = win_min(limit, depth);
        if depth <= ground + SEA_ANIMAL_BOTTOM_CLEARANCE {
            depth = ground + SEA_ANIMAL_BOTTOM_CLEARANCE;
        }
        path[i][2] = depth;
    }
}

/// `EEComplexUnit::UpdateWheels()`: each wheel's update.
pub fn update_wheels<H: UcHost + ?Sized>(h: &mut H, unit: u64) {
    h.edit_unit(unit, UnitEdit::AdvanceWheels);
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;

    use crate::units::uc_body::game::Game;
    impl UcgSeaRust for Game {
        fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
            crate::terrain::ground::mesh_z(x, y)
        }
        fn place(&mut self, unit: u64, [x, y, z]: [f32; 3]) {
            crate::units::u12a_small::game::cu_set_location(unit, x, y, z, true);
        }
        fn create_at(&mut self, class: u64, t: GeTransformation, player: i32, foundation: bool, creator: u64) -> u64 {
            crate::units::uc_create::base_create_unit_at(
                &mut Game::default(),
                class,
                t.m,
                i64::from(player),
                foundation,
                creator,
            )
        }
        fn sea_origin(&mut self, unit: u64) -> (f32, std::sync::Arc<ee_base::random::RandomStream>) {
            let query = crate::units::unit_queries::UnitQueries { unit, class: 0 };
            query.inspect_target(|target| {
                let depth = target.unit().map_or(0., |u| u.physical_model.location.m[2][3]);
                (depth, target.world.shared.random.clone())
            })
        }
        fn seabed(&mut self, unit: u64, at: [f32; 3]) -> f32 {
            crate::units::uu_ffi::seabed_depth(unit, at)
        }
    }

    /// `SeaAnimalAdjustPath(unit, path)` of `class` (the waypoints' class `AdjustPath` body 4).
    pub fn sea_animal_path(class: u64, unit: u64, path: &mut [[f32; 3]]) {
        sea_animal_adjust_path(&mut Game::default(), class, unit, path);
    }
}

#[cfg(not(test))]
pub use game::sea_animal_path;

#[cfg(test)]
#[path = "ucg_sea_tests.rs"]
pub(crate) mod tests;
