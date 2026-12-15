use super::*;
use crate::units::uc_mock::Mock;

const VOLCANO_RADII: i32 = -71;
const VOLCANO_DRAW: i32 = -72;
const VOLCANO_TILE: i32 = -73;

#[derive(Debug, PartialEq)]
enum FlightRead {
    Drop,
    Aim,
    Goal,
    Priest,
    Landing([f32; 3]),
    Path(u64, [f32; 3], bool),
}
use FlightRead::*;
#[derive(Default)]
pub struct RestFixture {
    flight: Vec<FlightRead>,
    height_at: Option<usize>,
    applies: bool,
    launcher_reads: Vec<u64>,
    elevation_rows: Vec<i64>,
    captures: Vec<EeCombatElevationIn>,
    audio: Option<([f32; 3], f32)>,
    doppler: Option<(u64, usize)>,

    pub terrain: i32,
    pub edges: Vec<[i32; 2]>,
    sight: f32,
    storage: u64,
    reachable: u64,
    checked: Vec<u64>,
    continents: Vec<[i32; 2]>,
    land: std::collections::VecDeque<bool>,
    facing: Option<([f32; 2], bool)>,
}
impl UcRestRust for Mock {
    fn drop_point(&mut self, _: u64) -> [f32; 3] {
        self.rest.flight.push(Drop);
        [0.; 3]
    }
    fn goal_destination(&mut self, _: u64, _: u64) -> [f32; 3] {
        self.rest.flight.push(Goal);
        [0.; 3]
    }
    fn priest_destination(&mut self, _: u64, _: &mut [f32; 3]) {
        self.rest.flight.push(Priest);
    }
    fn landing_point(&mut self, _: u64, p: &mut [f32; 3]) {
        self.rest.flight.push(Landing(*p));
    }
    fn priest_height(&mut self, _: (u64, u64), _: [f32; 3]) -> f32 {
        self.rest.height_at = Some(self.log.len());
        4.5
    }
    fn elevation_site(&mut self, class: crate::units::rec::ClassRef, _: u64, _: u64) -> (ElevationSite, FormulaTrace) {
        let crate::units::rec::ClassRef::Handle(class) = class else { panic!("expected class object") };
        (
            ElevationSite {
                category: self.class_profile(class).category as u32,
                target_category: 11,
                launcher: (7, 6.),
                high_bonus: 1.5,
                ..Default::default()
            },
            Default::default(),
        )
    }
    fn elevation_launcher(&mut self, unit: u64, _: u32) -> bool {
        if self.rest.applies {
            self.rest.launcher_reads.push(unit);
        }
        self.rest.applies
    }
    fn elevation_applies(&mut self, attacker: u32, target: u32) -> bool {
        (attacker, target) == (7, 11)
    }
    fn elevation_value(&mut self, row: i64) -> f32 {
        self.rest.elevation_rows.push(row);
        row as f32
    }
    fn capture_elevation(&mut self, _: FormulaTrace, input: &EeCombatElevationIn) -> f32 {
        self.rest.captures.push(*input);
        1.25
    }
    fn sound_height(&mut self, _: u64) -> f32 {
        0.5
    }
    fn sound_source(&mut self, unit: u64) -> (u64, std::sync::Arc<crate::units::audio::Sounds>) {
        (self.complex_handle(unit), Default::default())
    }
    fn sample_volume(&mut self, _: &crate::units::audio::Sounds, _: u64) -> f32 {
        0.25
    }
    fn spatial_sound(&mut self, v: f32, p: [f32; 3]) -> [f32; 3] {
        self.rest.audio = Some((p, v));
        [0.1, 0.2, 0.3]
    }
    fn doppler_pitch(&mut self, u: u64, _: f32, pitch: &mut f32) {
        self.rest.doppler = Some((u, self.seen_reads.len()));
        *pitch = 0.625;
    }

    fn sight_range(&mut self, _: u64) -> f32 {
        self.rest.sight
    }
    fn gathering_storage(&mut self, _: u64) -> u64 {
        self.rest.storage
    }
    fn accessible_storage(&mut self, storage: u64, unit: u64) -> bool {
        assert_eq!((storage, unit), (30, 2));
        true
    }
    fn healing_candidate(&mut self, _: u64, other: u64) -> bool {
        self.rest.checked.push(other);
        true
    }
    fn target_reachable(&mut self, _: u64, other: u64) -> bool {
        other == self.rest.reachable
    }
    fn target_continent(&mut self, _: u64) -> u64 {
        panic!("no target supplied")
    }
    fn tile_continent(&mut self, xy: [i32; 2]) -> u64 {
        self.rest.continents.push(xy);
        7
    }
    fn land_continent(&mut self, _: u64) -> bool {
        self.rest.land.pop_front().unwrap()
    }
    fn facing_point(&mut self, _: (u64, u64), xy: [f32; 2], tolerance: bool) -> bool {
        self.rest.facing = Some((xy, tolerance));
        true
    }

    fn missing_volcano(&mut self) {
        self.volcano_missing = true;
    }
    fn erupt_at(&mut self, unit: u64, point: [f32; 3]) {
        self.eruption = Some((unit, point));
    }

    fn volcano_site(&mut self, unit: u64) -> VolcanoSite {
        self.log.push((VOLCANO_RADII, 0, 0, 0));
        let site =
            self.floats.get(&VOLCANO_RADII).map(|f| [f[0], f[1]]).map(|radii| (radii, self.world_position(unit)));
        VolcanoSite { site, random: Default::default() }
    }
    fn volcano_draw(&mut self, _: &ee_base::random::RandomStream) -> f32 {
        let index = self.args(VOLCANO_DRAW).len();
        self.log.push((VOLCANO_DRAW, 0, 0, 0));
        self.floats.get(&VOLCANO_DRAW).map_or(0.0, |f| f[index])
    }
    fn volcano_tile_height(&mut self, [x, y]: [i32; 2]) -> Option<f32> {
        self.log.push((VOLCANO_TILE, 0, x.into(), y.into()));
        (x >= 0).then_some(3.5)
    }

    fn set_upgrade_media(
        &mut self,
        upgrade: crate::ids::StatsHandle,
        slot: crate::units::upgrade_media::MediaSlot,
        value: u64,
    ) {
        let upgrade = upgrade.raw_u64();
        // A media callback can reenter the World while resetting the upgrade.
        assert!(crate::world::game_hooks::with_world(|w| w.is_live_upgrade(upgrade)));
        self.log.push((-6, upgrade, slot as i64, value as i64));
    }

    fn path_toward(&mut self, unit: u64, _from: [f32; 3], to: [f32; 3], snap: bool) {
        self.rest.flight.push(Path(unit, to, snap));
    }
    fn aim_point(&mut self, _: u64, _target: [f32; 3]) -> [f32; 3] {
        self.rest.flight.push(Aim);
        [1.0, 2.0, 3.0]
    }
    fn units_near(&mut self, _center: [f32; 3], radius: f32) -> Vec<u64> {
        self.log.push((-5, 0, radius as i64, 0));
        vec![11, 12, 13]
    }
    fn block_ring(&mut self, corners: i32, ring: [i32; 4], tiles: &mut Vec<[i32; 2]>, append: bool) {
        self.rings.push((corners, ring, tiles.len(), append));
    }
    fn surrounding_tiles(&mut self, class: u64, unit: u64) -> Vec<[i32; 2]> {
        self.log.push((-6, class, unit as i64, 0));
        vec![[4, 5], [6, 7], [8, 9]]
    }
}

#[test]
fn a_helicopter_priest_aims_at_its_attack_and_lands() {
    let mut h = Mock::default().with_goal(9).with_goal_kind(GOAL_ATTACK_UNIT);
    helicopter_priest_path(&mut h, 1, 2);
    assert_eq!(h.rest.flight, [Drop, Aim, Landing([1., 2., 3.]), Path(2, [1., 2., 3.], false)]);
    let mut h = Mock::default().with_goal(9).with_goal_kind(GOAL_CAST_CALAMITY);
    helicopter_priest_path(&mut h, 1, 2);
    assert_eq!(h.rest.flight[..2], [Goal, Priest]);
    let mut h = Mock::default().with_goal_kind(GOAL_EXPLORE).cruise(7.0);
    helicopter_priest_path(&mut h, 1, 2);
    assert!(h.rest.flight.contains(&Landing([0., 0., 7.])));
}

#[test]
fn a_new_helicopter_priest_takes_its_height() {
    let mut h = Mock::default();
    helicopter_priest_created(&mut h, 1, 2);
    let (unit, completed, _) = h.transform_reads[0];
    assert_eq!(unit, 2);
    assert!(completed <= h.class_actions[0].2);
    let (at, id, z) = h.transform_writes[0];
    assert!(h.rest.height_at.unwrap() <= at);
    assert_eq!((id, z), (2, 4.5));
    assert!(h.edited(2, UnitEdit::Height(4.5)));
}

#[test]
fn the_next_resource_is_searched_around_the_storage_first() {
    let mut h = Mock::default().with_goal(9).with_goal_kind(GOAL_GATHER);
    h.rest.storage = 30;
    h.rest.sight = 2.5;
    let mut calls = Vec::new();
    let found = find_next_resource(&mut h, 1, 2, |center, range| {
        calls.push((center, range));
        if center == 30 {
            let mut nested = Mock::default();
            assert_eq!(find_next_resource(&mut nested, 1, 9, |u, _| u), 9);
            0
        } else {
            44
        }
    });
    assert_eq!(found, 44);
    assert_eq!(calls, [(30, 12), (2, 12)]);
}

#[test]
fn the_elevation_factor_reads_the_launcher_and_heights() {
    let mut h = Mock::default();
    h.rest.applies = true;
    assert_eq!(elevation_factor(&mut h, 1, 2, 3), 1.25);
    assert_eq!(h.rest.launcher_reads, [2]);
    assert_eq!(h.rest.elevation_rows, [53, 54, 55, 56]);
    assert_eq!(h.rest.captures[0].own_z, 6.);
    assert_eq!(h.rest.captures[0].high_bonus, 1.5);
    let mut h = Mock::default();
    elevation_factor(&mut h, 1, 2, 3);
    assert!(h.rest.elevation_rows.is_empty());
    assert_eq!(h.rest.captures, [EeCombatElevationIn::default()]);
}

#[test]
fn a_simple_unit_sounds_at_its_tile_corner() {
    let mut h = Mock::default().with_coords(4, 5);
    let (mut v, mut p, mut q) = (9.0f32, 9.0f32, 9.0f32);
    let mut outs = SoundOuts { volume: &mut v, pan: &mut p, pitch: &mut q };
    base_sound(&mut h, 1, 2, 0, &mut outs);
    assert_eq!((*outs.volume, *outs.pan, *outs.pitch), (0.1, 0.2, 0.3));
    assert_eq!(h.rest.audio, Some(([4., 5., 0.5], 1.)));
    let mut h = Mock::default().with_complex(8).placed();
    helicopter_priest_sound(&mut h, 1, 2, 0, &mut outs);
    assert_eq!(h.rest.doppler, Some((2, 0)));
    assert_eq!(h.seen_reads.last().unwrap().1, 8);
    assert_eq!(q, 0.625);
    assert_eq!(v, 0.0);
}

#[test]
fn registration_reads_pending_types_before_publishing_their_slots() {
    use crate::ids::ClassId;
    use crate::world::game_hooks::with_world_mut;
    with_world_mut(|world| {
        let table = world.unit_classes_mut();
        table.assign_slots(10);
        let handles = [table.alloc_pending(), table.alloc_pending()];
        for (handle, kind) in handles.into_iter().zip([4, 7]) {
            assert!(table.by_handle(handle).is_none());
            table.by_handle_mut(handle).unwrap().fields.mUnitType = kind;
        }
        table.register_pending(0);
        for handle in handles {
            table.register_pending(handle);
        }
        assert_eq!(table.sorted_types(), &[ClassId::new(4), ClassId::new(7)]);
        assert_eq!(table.handle_at(0), None);
        assert_eq!(table.handle_at(4), Some(handles[0]));
        assert_eq!(table.handle_at(7), Some(handles[1]));
        table.clear();
    });
}

#[test]
fn the_class_table_releases() {
    use crate::{
        ids::ClassId,
        world::{UnitClass, UnitClassTable},
    };
    let mut table = UnitClassTable::new();
    let id = ClassId::new(1);
    let handle = table.insert(id, UnitClass::new());
    assert_eq!(table.id_of_handle(handle), Some(id));
    release_classes(&mut table);
    assert_eq!(table.len(), 2);
    assert!(table.get(id).is_none() && table.by_handle(handle).is_none());
}

#[test]
fn only_the_final_unit_sets_the_time() {
    let mut world = crate::World::new();
    let id = crate::ids::ClassId::new(3);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mUnitClass = Some(id);
    let (first, handle) = world.units_mut().insert(unit, false);
    unit_removed(&mut world, handle, || panic!("class slot missing"));

    let mut class = crate::world::UnitClass::new();
    class.fields.mNumUnits = 2;
    class.fields.mLastUnitGoneTime = 5;
    world.unit_classes_mut().insert(id, class);
    unit_removed(&mut world, handle, || panic!("another unit is still alive"));
    let fields = &world.class(id).unwrap().fields;
    assert_eq!((fields.mNumUnits, fields.mLastUnitGoneTime), (1, 5));

    let mut last = Box::new(crate::world::Unit::new(true));
    last.unit.mUnitClass = Some(id);
    let (_, second) = world.units_mut().insert(last, false);
    world.units_mut().remove(first);
    unit_removed(&mut world, handle, || panic!("removed unit"));
    unit_removed(&mut world, second, || 1234);
    let fields = &world.class(id).unwrap().fields;
    assert_eq!((fields.mNumUnits, fields.mLastUnitGoneTime), (0, 1234));
}

#[test]
fn camouflage_preserves_the_timer() {
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mCamouflageTimer = 0x8000_0005;
    let (id, handle) = world.units_mut().insert(unit, false);
    let mut h = Mock::default();
    for value in [false, true] {
        set_camouflaged(&mut h, handle, value);
        h.edits.pop().unwrap().2.apply_in(&mut world, handle).unwrap();
        assert_eq!(world.units().get(id).unwrap().complex.mCamouflageTimer, if value { 0x8000_0005 } else { 5 });
    }
}

#[test]
fn group_speed_takes_precedence_until_the_group_splits_or_retires() {
    let mut world = crate::World::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mInverseMaxVelocity = 0.25;
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
    let group = world.groups_mut().alloc(Default::default());
    unit.complex.mActiveGroup = Some(group);
    let (id, _) = world.units_mut().insert(unit, false);
    let read = |world: &crate::World| inverse_max_velocity(world, world.units().get(id).unwrap());
    let fields = &mut world.groups_mut().get_mut(group).unwrap().fields;
    fields.mMovesTogether = true;
    fields.mInverseSpeed = 0.75;
    assert_eq!(read(&world), 0.75);
    world.groups_mut().get_mut(group).unwrap().fields.mMovesTogether = false;
    assert_eq!(read(&world), 0.25);
    world.groups_mut().remove(group);
    assert_eq!(read(&world), 0.25);
}

#[test]
fn small_unit_bodies() {
    let mut h = Mock::default().on_tile(4);
    base_tile(&mut h, 2, false);
    assert_eq!(h.ground.tiles, [(4, 2, false)]);
    let mut h = Mock::default();
    assert_eq!(distance_3d(&mut h, 2, [1.0, 2.0, 2.0]), 9.0);
}

#[test]
fn the_parts_follow_their_links() {
    let mut h = Mock::default();
    h.next_parts.extend([(1, 2), (2, 3)]);
    h.previous_parts.extend([(3, 2), (2, 1)]);
    assert_eq!(last_linked(&mut h, 1), 3);
    assert_eq!(fourth_part(&mut h, 1), 1);
    assert_eq!(second_part(&mut h, 1), 0);
    assert_eq!(first_part(&mut h, 3), 1);
}

#[test]
fn the_volcano_erupts_toward_a_random_point() {
    let mut h = Mock::default();
    assert!(erupt_volcano(&mut h, 1, 2));
    assert!(h.volcano_missing);
    assert_eq!(h.eruption, Some((2, [0., 0., 3.5])));
    assert_eq!(h.position_reads, [(1, 2)]);
    assert_eq!(h.ops(), [VOLCANO_RADII, VOLCANO_DRAW, VOLCANO_DRAW, VOLCANO_TILE]);
}

#[test]
fn the_target_near_is_the_last_healable_reachable_unit() {
    let mut h = Mock::default();
    h.rest.sight = 6.;
    h.rest.reachable = 12;
    assert_eq!(find_target_near(&mut h, 2, 0.0), Some(12));
    assert_eq!(h.rest.checked, [13, 12]);
    assert_eq!(h.args(-5), [(0, 6, 0)]);
}

#[test]
fn explicit_range_without_a_reachable_healee_returns_none() {
    let mut h = Mock::default();
    h.rest.sight = 6.;
    assert_eq!(find_target_near(&mut h, 2, 3.0), None);
    assert_eq!(h.rest.checked, [13, 12, 11]);
    assert_eq!(h.args(-5), [(0, 3, 0)]);
}

#[test]
fn the_container_continent_scans_the_tiles_from_the_end() {
    let mut h = Mock::default().with_tile(8);
    h.rest.land.extend([false, true]);
    assert_eq!(container_continent(&mut h, 1, 2, 0), 7);
    assert_eq!(h.rest.continents, [[8, 9], [6, 7]]);
    assert_eq!(h.ops()[0], -6);
}

#[test]
fn a_free_tile_is_no_cliff_water_space_or_edge() {
    let mut h = Mock::default().with_tile(4);
    h.rest.terrain = 3;
    assert!(tile_free(&mut h, 1, 2));
    let mut h = Mock::default().with_tile(4);
    h.rest.terrain = TERRAIN_SPACE;
    assert!(!tile_free(&mut h, 1, 2));
    assert!(h.rest.edges.is_empty());
}

#[test]
fn a_unit_faces_its_target_tile_centre_when_simple() {
    let mut h = Mock::default().with_coords(3, 4);
    assert!(faces_target(&mut h, 1, 2, 9, true));
    assert_eq!(h.rest.facing, Some(([3.5, 4.5], true)));
}

#[test]
fn the_base_ring_empties_the_list_unless_appending() {
    let mut h = Mock::default().tile_size(3);
    let mut tiles = vec![[1, 2], [3, 4]];
    base_surrounding(&mut h, 1, 2, &mut tiles, 1, false);
    assert!(tiles.is_empty());
    tiles.push([5, 6]);
    base_surrounding(&mut h, 1, 2, &mut tiles, 0, true);
    assert_eq!(tiles, [[5, 6]]);
    assert_eq!(h.rings, [(1, [0, 0, 3, 3], 0, false), (0, [0, 0, 3, 3], 1, true)]);
}

#[test]
fn upgrade_cursor_keeps_the_initial_bound_but_rechecks_reloaded_slots() {
    let mut cursor = UpgradeCursor::default();
    assert_eq!(cursor.advance(4, &[0, 0x100, 0, 0x200]).unwrap().raw_u64(), 0x100);
    let reloaded = [0, 0, 0x300, 0, 0x400];
    assert_eq!(cursor.advance(5, &reloaded).unwrap().raw_u64(), 0x300);
    assert!(cursor.advance(5, &reloaded).is_none());
}

#[test]
fn an_upgrade_copies_its_class_then_reapplies() {
    use crate::world::unit_class_fields::{GraphicObjectHandle, SoundObjectHandle};
    let mut base = crate::world::UnitClass::new();
    base.fields.mRange = 11.0;
    base.fields.mScale = 1.5;
    base.links.mModel = GraphicObjectHandle::from_raw(20);
    base.links.mAcknowledgeSounds = [21, 22].map(SoundObjectHandle::from_raw);
    base.links.mCreationSound = SoundObjectHandle::from_raw(23);
    base.links.mDeathSound = SoundObjectHandle::from_raw(24);
    base.links.mSelectionSounds = [25, 26].map(SoundObjectHandle::from_raw);
    base.links.mButton = crate::world::unit_class_fields::ButtonHandle::from_raw(19);
    let (_classes, _) = crate::world::unit_class::install_test_classes(vec![None, Some(base)]);
    let (player, upgrade, initial) = crate::world::game_hooks::with_world_mut(|w| {
        assert_eq!(create_upgrade(w, ClassId::new(0)), 0);
        let handle = create_upgrade(w, ClassId::new(1));
        let u = w.upgrade(handle).unwrap();
        assert_eq!(u.class_id(), Some(ClassId::new(1)));
        assert_eq!(u.button_handle(), 19);
        assert_eq!(u.model_handle(), 20);
        assert_eq!(u.links.mAcknowledgeSounds.map(|s| s.raw()), [21, 22]);
        assert_eq!(u.links.mCreationSound.raw(), 23);
        assert_eq!(u.links.mDeathSound.raw(), 24);
        assert_eq!(u.links.mSelectionSounds.map(|s| s.raw()), [25, 26]);
        assert_eq!((u.fields.mMediaCount, u.fields.mButtonLoadCount), (0, 0));
        let fields = u.fields;
        let mut p = Box::new(crate::world::Player::new());
        p.objects.upgrades = vec![0, handle];
        (w.register_unplaced_player(p), handle, fields)
    });
    let mut h = Mock::default();
    crate::world::game_hooks::with_world_mut(|world| {
        let u = world.upgrade_mut(upgrade).unwrap();
        u.total_cost = 79;
        u.fields.mMaxHitPoints = 42;
    });
    let mut cursor = UpgradeCursor::default();
    let (before, after) = refresh_upgrade(&mut h, player, &mut cursor).unwrap();
    assert_eq!(before.hit_points, 42);
    assert_eq!(after.hit_points, initial.mMaxHitPoints);
    assert!(refresh_upgrade(&mut h, player, &mut cursor).is_none());
    crate::world::game_hooks::with_world_mut(|w| drop(w.take_player_by_addr(player as usize)));
    assert_eq!(
        h.args(-6),
        [(1, 20), (4, 21), (5, 22), (2, 23), (3, 24), (6, 25), (7, 26)].map(|(slot, value)| (upgrade, slot, value))
    );
    let u = crate::world::game_hooks::with_world_mut(|w| w.remove_upgrade(upgrade)).unwrap();
    assert_eq!(u.total_cost, 0);
    assert_eq!(u.fields, initial);
    assert_eq!((u.fields.mRange, u.fields.mScale), (11.0, 1.5));
    assert!(u.fields.mIsInitialized);
}

#[test]
fn volcano_retries_off_map_after_two_draws_and_uses_the_accepted_tile_height() {
    let mut h = Mock::default()
        .float(VOLCANO_RADII, [2.0, 6.0, 0.0, 0.0])
        .with_position([1.25, 4.25, 8.0])
        .float(VOLCANO_DRAW, [0.0, 0.0, 0.5, 0.75]);
    assert!(erupt_volcano(&mut h, 1, 2));
    assert!(!h.volcano_missing);
    assert_eq!(h.args(VOLCANO_RADII).len(), 1);
    assert_eq!(h.args(VOLCANO_DRAW).len(), 4);
    assert_eq!(h.args(VOLCANO_TILE), [(0, -1, 4), (0, 6, 4)]);
    let (u, [x, y, z]) = h.eruption.unwrap();
    assert_eq!(u, 2);
    assert!((x - 6.25).abs() < 0.001 && (y - 4.25).abs() < 0.001);
    assert_eq!(z, 3.5);
}

#[test]
fn orbital_tick_updates_only_the_active_prefix_in_one_edit() {
    use crate::world::unit_fields::EeUnitsOrbital;
    use ee_base::math::um::{PI, TWO_PI};
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mNumOrbitals = 3;
    unit.complex.mOrbitals = vec![
        EeUnitsOrbital { angle: 3.0, speed: 2.0, ..Default::default() },
        EeUnitsOrbital { angle: -3.0, speed: -2.0, ..Default::default() },
        EeUnitsOrbital { angle: PI, speed: 0.0, ..Default::default() },
        EeUnitsOrbital { angle: 1.0, speed: 1.0, ..Default::default() },
    ];
    let (id, handle) = world.units_mut().insert(unit, false);
    world.shared.clock.update(|tick| tick.mTickSeconds = 0.5);
    world.shared.clock.publish();
    let mut h = Mock::default();
    update_orbitals(&mut h, handle);
    assert_eq!(h.edits.len(), 1);
    let (_, target, edit) = h.edits[0];
    edit.apply_in(&mut world, target).unwrap();
    let angles: Vec<_> = world.units().get(id).unwrap().complex.mOrbitals.iter().map(|o| o.angle).collect();
    assert_eq!(angles, [4.0 - TWO_PI, -4.0 + TWO_PI, PI, 1.0]);
}

#[test]
fn only_selectable_classes_are_listed_in_table_order_with_unsigned_domains() {
    let mut world = crate::World::new();
    let table = world.unit_classes_mut();
    for (index, unit_type, domains, selectable) in [(1, 99, 0x81, true), (2, 12, 1, false), (3, 17, 4, true)] {
        let mut c = crate::world::UnitClass::new();
        c.fields.mUnitType = unit_type;
        c.fields.mDomains = domains;
        c.fields.mIsScenarioSelectable = selectable;
        table.insert(crate::ids::ClassId::new(index), c);
    }
    for index in [3, 2, 4, 1] {
        table.push_sorted_type(crate::ids::ClassId::new(index));
    }
    assert_eq!(
        ScenarioUnitCatalog::snapshot(table).favorites(),
        [ScenarioUnitType { unit_type: 17, domains: 4 }, ScenarioUnitType { unit_type: 99, domains: 0x81 },]
    );
}

#[test]
fn object_picker_uses_sparse_slot_order_excludes_projectiles_and_keeps_slot_zero() {
    let mut table = crate::world::UnitClassTable::new();
    for (slot, category, selectable) in [(1, 9, true), (3, 12, true), (5, 0, false), (7, 0, true), (9, 1, true)] {
        let mut class = crate::world::UnitClass::new();
        class.fields.mCategory = category;
        class.fields.mIsScenarioSelectable = selectable;
        class.fields.mNameStringID = 100 + i32::from(slot);
        table.insert(ClassId::new(slot), class);
    }
    table.push_sorted_type(ClassId::new(9));
    table.push_sorted_type(ClassId::new(1));
    let mut expected = [(0, None), (7, Some(107)), (9, Some(109))].map(|(id, name)| (ClassId::new(id), name));
    assert_eq!(ScenarioUnitCatalog::snapshot(&table).objects(), expected);

    let catalog = ScenarioUnitCatalog::snapshot(&table);
    assert_eq!(catalog.class_name(5), Some(105));
    assert_eq!(catalog.class_name(-1), None);
    assert_eq!(catalog.class_name(8), None);
    assert_eq!(catalog.class_name(65543), None);
    let mut zero = crate::world::UnitClass::new();
    zero.fields.mNameStringID = 42;
    zero.fields.mIsScenarioSelectable = true;
    table.insert(ClassId::new(0), zero);
    expected[0].1 = Some(42);
    assert_eq!(ScenarioUnitCatalog::snapshot(&table).objects(), expected);
}

#[test]
fn elevation_uses_launcher_height_and_target_class_from_the_supplied_world() {
    let mut world = crate::World::new();
    let mut class = |i, category| {
        let mut record = crate::world::UnitClass::new();
        record.fields.mCategory = category;
        world.unit_classes_mut().insert(crate::ids::ClassId::new(i), record)
    };
    let missile = class(1, 17);
    class(2, 7);
    class(3, 11);
    let mut shot = Box::new(crate::world::Unit::new(true));
    shot.complex.mLauncherClass = Some(crate::ids::ClassId::new(2));
    let owner = crate::ids::PlayerId::new(1).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.saved.mHighGroundBonus = 0.25;
    world.set_player(owner, player);
    shot.rts.mPlayer = Some(owner);
    shot.complex.mHeight = 6.;
    shot.physical_model.location.m[2][3] = 18.;
    let (_, unit) = world.units_mut().insert(shot, false);
    let mut defender = Box::new(crate::world::Unit::new(true));
    defender.unit.mUnitClass = Some(crate::ids::ClassId::new(3));
    defender.physical_model.location.m[2][3] = -2.;
    let (_, target) = world.units_mut().insert(defender, false);
    assert_eq!(
        ElevationSite::read(&world, missile.into(), unit, target),
        ElevationSite {
            category: 17,
            target_category: 11,
            launcher: (7, 6.),
            own_z: 18.,
            target_z: -2.,
            high_bonus: 0.25
        }
    );
    assert_eq!(ElevationSite::read(&world, 0u64.into(), 0, 0), ElevationSite::default());
}
