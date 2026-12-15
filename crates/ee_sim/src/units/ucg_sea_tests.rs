use super::*;
use crate::units::uc_mock::Mock;

#[derive(Default)]
pub(crate) struct Sea {
    mesh: f32,
    probes: Vec<[f32; 2]>,
    creation: Option<(i32, bool, u64)>,
    created_at: usize,
    location: [f32; 3],
    placed: Option<(u64, [f32; 3])>,
    seabed: Option<(u64, [f32; 3])>,
    draws: usize,
    ranges: Vec<[f32; 2]>,
    sample: f32,
}
impl UcgSeaRust for Mock {
    fn seabed(&mut self, unit: u64, at: [f32; 3]) -> f32 {
        self.sea.seabed = Some((unit, at));
        -3.0
    }
    fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
        self.sea.probes.push([x, y]);
        self.sea.mesh
    }
    fn place(&mut self, unit: u64, at: [f32; 3]) {
        self.sea.placed = Some((unit, at))
    }
    fn create_at(&mut self, _: u64, t: GeTransformation, player: i32, foundation: bool, creator: u64) -> u64 {
        self.sea.creation = Some((player, foundation, creator));
        self.sea.created_at = self.ground_calls.len();
        self.sea.location = [t.m[0][3], t.m[1][3], t.m[2][3]];
        40
    }
    fn sea_origin(&mut self, unit: u64) -> (f32, std::sync::Arc<ee_base::random::RandomStream>) {
        let mut t = GeTransformation::IDENTITY;
        self.read_transform(unit, &mut t.m);
        (t.m[2][3], Default::default())
    }
    fn random(&mut self, _: &ee_base::random::RandomStream) -> f32 {
        self.sea.draws += 1;
        0.1
    }
    fn random_range(&mut self, _: &ee_base::random::RandomStream, low: f32, high: f32) -> f32 {
        self.sea.ranges.push([low, high]);
        self.sea.sample
    }
}

#[test]
fn only_cattails_find_their_water_tile() {
    use crate::units::kinds::EE_CLASS_KIND_AMBIENT;
    assert!(Projection::for_class(EE_CLASS_KIND_AMBIENT, 7, 0.0).is_none());
    let cattails = Projection::for_class(EE_CLASS_KIND_AMBIENT, UNIT_TYPE_AMB_CATTAILS_1, 0.0).unwrap();
    assert_eq!(cattails.tile(Ge3DLine::default(), [2.5, 3.5, 4.0], |_| panic!("no terrain projection")), [0, 0]);
}

fn sloped_line() -> Ge3DLine {
    Ge3DLine { direction: ee_base::math::types::GeVector { x: 1.0, y: -1.0, z: -1.0 }, ..Default::default() }
}

#[test]
fn a_submarine_stays_over_the_sea_floor() {
    let mut h = Mock::default();
    h.sea.mesh = -2.0;
    let mut p = [1.0, 2.0, -5.0];
    submerged_ground_location(&mut h, &mut p);
    assert_eq!(p, [1.0, 2.0, -2.0]);
    assert_eq!(h.sea.probes[0], [1.0, 2.0]);
    let mut p = [1.0, 2.0, -1.0];
    submerged_ground_location(&mut h, &mut p);
    assert_eq!(p[2], -1.0);
}

#[test]
fn a_submarine_tile_asks_the_ground_under_the_cruise_depth() {
    let projection = Projection::for_class(crate::units::kinds::EE_CLASS_KIND_SUBMERGED_NAVAL, 0, 1.0).unwrap();
    let tile = projection.tile(sloped_line(), [6.5, 7.5, 3.0], |p| {
        assert_eq!([p.x, p.y, p.z], [10.5, 3.5, -1.0]);
        0.5
    });
    assert_eq!(tile, [9, 5]);
}

#[test]
fn a_new_submarine_is_grounded_then_put_on_the_seabed() {
    let mut h = Mock::default().with_complex(41);
    h.grounded = Some([1.0, 2.0, -0.5]);
    let mut m = [[0.0f32; 4]; 4];
    m[0][3] = 1.0;
    m[1][3] = 2.0;
    let unit = submerged_create_unit_at(&mut h, 1, &m, -1, true, 9);
    assert_eq!(unit, 40);
    assert_eq!(h.sea.creation, Some((-1, true, 9)));
    assert_eq!(h.sea.seabed, Some((41, [1.0, 2.0, -0.5])));
    assert_eq!(h.sea.placed, Some((41, [1.0, 2.0, -3.0])));
    let mut h = Mock::default();
    submerged_create_unit(&mut h, 1, [3.0, 4.0, -4.0], 2, false, 0);
    assert_eq!(h.ground_calls[0].1, [3.0, 4.0, -4.0]);
    assert_eq!(h.sea.creation, Some((2, false, 0)));
    assert_eq!(h.sea.created_at, 1);
}

#[test]
fn a_submarine_joins_its_tile_as_its_complex_unit() {
    let mut h = Mock::default().with_complex(8).with_tile(5);
    submerged_add_to_tile(&mut h, 1, 7);
    assert_eq!(h.ground.tiles, [(5, 8, true)]);
    let mut h = Mock::default().with_complex(8);
    submerged_add_to_tile(&mut h, 1, 7);
    assert!(h.ground.tiles.is_empty());
}

#[test]
fn a_submarine_arrives_when_slow_or_sinking() {
    let mut h = Mock::default();
    h.ground.hull.sinking = true;
    assert!(submerged_has_arrived(&mut h, 1, 2, 9.0));
    let mut h = Mock::default().with_coords(3, 0);
    assert!(submerged_has_arrived(&mut h, 1, 2, 0.05));
    assert!(!submerged_has_arrived(&mut h, 1, 2, 0.06));
    let mut h = Mock::default();
    h.ground.waypoints.0 = 2;
    h.ground.hull.radius = 1.0;
    assert!(submerged_has_arrived(&mut h, 1, 2, 1.0));
    assert!(!submerged_has_arrived(&mut h, 1, 2, 1.5));
}

#[test]
fn a_fish_path_stays_between_the_surface_and_the_floor() {
    let mut h = Mock::default();
    h.sea.mesh = -2.0;
    h.sea.sample = 0.4;
    let mut path = [[1.0, 1.0, 0.0], [2.0, 2.0, 0.0]];
    sea_animal_adjust_path(&mut h, 1, 2, &mut path);
    // from depth 0: target min(-0.6, -0.8) = -0.8, step 0.4 down: -0.4, capped at -0.6
    assert_eq!(path[1][2], -0.6);
    assert_eq!(path[0][2], -1.0);
    assert_eq!(h.sea.draws, 0);
    assert_eq!(h.sea.probes, [[2.0, 2.0], [1.0, 1.0]]);
    assert_eq!(h.sea.ranges.len(), 4);
}

#[test]
fn a_dolphin_may_dive_after_its_first_point() {
    let mut h = Mock::default().unit_type(UNIT_TYPE_RES_DOLPHIN);
    h.sea.mesh = -10.0;
    h.sea.sample = 0.5;
    let mut path = [[1.0, 1.0, 0.0], [2.0, 2.0, 0.0], [3.0, 3.0, 0.0]];
    sea_animal_adjust_path(&mut h, 1, 2, &mut path);
    // the last point never dives (surfaced), the middle one draws, the first never draws
    assert_eq!(h.sea.draws, 1);
    assert_eq!(h.sea.ranges[2][..2], [0.45, 0.85]);
    assert_eq!(h.sea.ranges[1][..2], [0.2, 1.2]);
}

#[test]
fn each_wheel_updates() {
    use crate::world::unit_fields::EeUnitsWheel;
    let mut w = crate::World::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mMaxVelocity = 4.0;
    stats.fields.mInverseMaxVelocity = 0.25;
    let stats = w.register_upgrade(stats);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mStats = crate::ids::StatsHandle::from_u64(stats);
    unit.physical_model.scale = 2.0;
    unit.complex.mCurrentPhysicsAction = 0;
    unit.complex.mVelocity = 2.0;
    unit.complex.mNumWheels = 3;
    unit.complex.mWheels =
        [1.0, 2.0, 0.0, 1.0].map(|radius| EeUnitsWheel { radius, angle: 1.0, ..Default::default() }).to_vec();
    let (id, handle) = w.units_mut().insert(unit, false);
    w.shared.clock.update(|tick| tick.mTickSeconds = 0.5);
    w.shared.clock.publish();
    let mut h = Mock::default();
    update_wheels(&mut h, handle);
    assert_eq!(h.edits.len(), 1);
    let (_, target, edit) = h.edits[0];
    edit.apply_in(&mut w, target).unwrap();
    let angles: Vec<_> = w.units().get(id).unwrap().complex.mWheels.iter().map(|x| x.angle).collect();
    assert_eq!(angles, [0.5, 0.75, 1.0, 1.0]);
}

#[test]
fn the_water_and_cruise_tiles() {
    use crate::units::kinds::{EE_CLASS_KIND_NAVAL, EE_CLASS_KIND_SPACE_BUILDING};
    for (kind, expected) in [(EE_CLASS_KIND_SPACE_BUILDING, [6, 7]), (EE_CLASS_KIND_NAVAL, [9, 4])] {
        let p = Projection::for_class(kind, 0, 3.0).unwrap();
        assert_eq!(p.tile(sloped_line(), [6.5, 7.5, 3.0], |_| panic!("no terrain projection")), expected);
    }
}

#[test]
fn water_units_are_made_on_the_water_plane() {
    let mut h = Mock::default();
    assert_eq!(naval_citizen_create_unit(&mut h, 1, 3, 4, 2, true, 9), 40);
    assert_eq!(h.sea.creation, Some((2, true, 9)));
    assert_eq!(h.sea.location, [3.0, 4.0, 0.0]);
    let mut m = [[0.0f32; 4]; 4];
    m[2][3] = 5.0;
    assert_eq!(naval_priest_create_unit_at(&mut h, 1, &m, 2, false, 9), 40);
    assert_eq!(h.sea.location[2], 0.0);
}

#[test]
fn docks_sit_on_the_water_and_buildings_just_above_the_ground() {
    let mut p = [1.0f32, 2.0, 3.0];
    let mut h = Mock::default().unit_type(UNIT_TYPE_DOCK);
    building_ground_location(&mut h, 1, &mut p);
    assert_eq!(p[2], 0.0);
    let mut h = Mock::default();
    building_ground_location(&mut h, 1, &mut p);
    assert_eq!(p[2], BUILDING_LIFT);
}
