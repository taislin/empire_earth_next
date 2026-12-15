use super::*;

use crate::units::unit_save::*;

/// A file of primitive values: the saves push, the loads pop (a read past the end fails, leaving the old value);
/// every operation recorded; the sections and parts read and write nothing (their C++ is not here).
#[derive(Default)]
struct File {
    sections: Vec<&'static str>,
    loaded: Option<Box<crate::world::Unit>>,
    live: Option<crate::units::dop_load::EeUnitsLiveState>,
    data: std::collections::VecDeque<(i64, u32, u8)>,
    log: Vec<&'static str>,
    fail_at: Option<usize>,
    reads: usize,
}

impl crate::units::save_prim::SaveIo for File {
    fn transfer(&mut self, field: crate::units::save_prim::Primitive<'_>) -> i32 {
        use crate::units::save_prim::Primitive::*;
        let slot = match field {
            WriteU32(v) => (i64::from(v), 0, 0),
            WriteI32(v) => (i64::from(v), 0, 0),
            WriteF32(v) => (0, v.to_bits(), 0),
            WriteBool(v) => (0, 0, u8::from(v)),
            WriteU16(v) => (i64::from(v), 0, 0),
            read => {
                self.log.push(match &read {
                    ReadU32(_) => "u32",
                    ReadI32(_) => "i32",
                    ReadU16(_) => "u16",
                    ReadF32(_) => "f32",
                    ReadBool(_) => "bool",
                    _ => unreachable!(),
                });
                self.reads += 1;
                if self.fail_at == Some(self.reads) {
                    return 1;
                }
                let Some((i, f, b)) = self.data.pop_front() else { return 1 };
                match read {
                    ReadU32(v) => *v = i as u32,
                    ReadI32(v) => *v = i as i32,
                    ReadU16(v) => *v = i as u16,
                    ReadF32(v) => *v = f32::from_bits(f),
                    ReadBool(v) => *v = b != 0,
                    _ => unreachable!(),
                }
                return 0;
            }
        };
        self.data.push_back(slot);
        0
    }
}
impl crate::units::dop_load::Restore for File {
    fn edit(&mut self, edit: crate::units::dop_records::UnitEdit) {
        edit.apply(self.loaded.get_or_insert_with(|| Box::new(crate::world::Unit::new(true))));
    }
    fn turrets(&self) -> Vec<f32> {
        vec![]
    }
    fn defer(&mut self, state: crate::units::dop_load::EeUnitsLiveState) {
        self.live = Some(state)
    }
}

impl File {
    fn update(&mut self, f: impl FnOnce(&mut Unit)) {
        f(self.loaded.get_or_insert_with(|| Box::new(Unit::new(true))))
    }
}
impl Loader for File {
    fn launcher_class(&mut self, _: u32) {}
    fn scale(&mut self, v: f32) {
        self.update(|u| u.physical_model.scale = v)
    }
    fn start_action(&mut self, _: u32) {}
    fn release_attacker(&mut self) {
        self.update(|u| u.complex.mLastAttacker = None)
    }
    fn release_owner(&mut self) {
        self.update(|u| u.complex.mOwner = None)
    }
    fn allocate_turrets(&mut self, count: u32) {
        self.update(|u| u.complex.mTurretAngles.resize(count as usize, 0.))
    }
    fn turret(&mut self, _: usize) -> i32 {
        0
    }
    fn waypoints(&mut self) -> i32 {
        self.sections.push("waypoints");
        0
    }
    fn goal_queues(&mut self) -> i32 {
        self.sections.push("goals");
        self.data.pop_front();
        self.data.pop_front();
        0
    }
    fn last_map_position(&mut self) -> i32 {
        self.sections.push("map");
        0
    }
    fn contact_x(&mut self) -> i32 {
        self.data.pop_front();
        0
    }
    fn contact_y(&mut self) -> i32 {
        self.data.pop_front();
        0
    }
    fn contact_z(&mut self) -> i32 {
        self.data.pop_front();
        0
    }
    fn projectile_start(&mut self) -> i32 {
        0
    }
    fn location(&mut self) -> i32 {
        0
    }
    fn angular_velocity(&mut self) -> i32 {
        0
    }
    fn orientation(&mut self) -> i32 {
        0
    }
    fn pair(&mut self) -> i32 {
        0
    }
    fn color(&mut self) -> i32 {
        0
    }
    fn fire_effect(&mut self) -> i32 {
        0
    }
    fn path(&mut self) -> i32 {
        0
    }
}
impl Writer for File {
    fn maximum(&mut self, _: Maximum) -> i64 {
        100
    }
    fn id(&mut self, key: SavedId) -> i64 {
        match key {
            SavedId::PatrolGroup => 502,
            SavedId::LastResource => 515,
            SavedId::Herd => 512,
            _ => 500,
        }
    }
    fn scale(&mut self) -> f32 {
        0.
    }
    fn contact(&mut self, _: usize) -> f32 {
        0.
    }
    fn collision_tile(&mut self) -> (i64, i64) {
        (0, 0)
    }
    fn save_build_queue(&mut self) -> i32 {
        self.data.push_back((0, 0, 0));
        0
    }
    fn save_citizen_queue(&mut self) -> i32 {
        self.data.push_back((0, 0, 0));
        0
    }
    fn save_cargo(&mut self) -> i32 {
        self.data.push_back((0, 0, 0));
        0
    }
    fn save_waypoints(&mut self) -> i32 {
        0
    }
    fn save_turret_angles(&mut self) -> i32 {
        self.data.push_back((0, 0, 0));
        0
    }
    fn save_goal_queues(&mut self) -> i32 {
        0
    }
    fn save_held_units(&mut self) -> i32 {
        self.data.push_back((0, 0, 0));
        0
    }
    fn save_unit_variables(&mut self) -> i32 {
        self.data.push_back((0, 0, 0));
        0
    }
    fn save_ignored_targets(&mut self) -> i32 {
        0
    }
    fn save_bounded_path_tiles(&mut self) -> i32 {
        0
    }
    fn save_contacts(&mut self) -> i32 {
        0
    }
    fn save_projectile_start(&mut self) -> i32 {
        0
    }
    fn save_location(&mut self) -> i32 {
        0
    }
    fn save_angular_velocity(&mut self) -> i32 {
        0
    }
    fn save_orientation(&mut self) -> i32 {
        0
    }
    fn save_pair(&mut self) -> i32 {
        0
    }
    fn save_color(&mut self) -> i32 {
        0
    }
    fn save_fire_effect(&mut self) -> i32 {
        0
    }
    fn save_path(&mut self) -> i32 {
        0
    }
    fn save_last_map_position(&mut self) -> i32 {
        0
    }
}
fn records() -> (EeUnitsRtsUnitFields, EeUnitsUnitFields, EeUnitsComplexUnitFields) {
    let rts = EeUnitsRtsUnitFields {
        mTileX: 40,
        mTileY: 41,
        mUnitID: 0x0300_0102,
        mIsQueuedForDelete: true,
        mIsValid: true,
        ..Default::default()
    };
    let unit = EeUnitsUnitFields { mResourceType: 2, mHitPoints: 50, mResourceAmount: 300, ..Default::default() };
    let cx = EeUnitsComplexUnitFields {
        mHeight: 1.25,
        mVelocity: 3.5,
        mF220: 6.25,
        mCurrentResearch: 100000,
        mAnimation: 7,
        mFacing: 3,
        mLaunchYaw: 0.5,
        mExitingUnitID: -1,
        mReloadTimer: 250,
        mRottingAwayTime: 9,
        mHealSearchTimer: 0.75,
        mAmmunition: 4,
        mTimesUpdated: 1234,
        mConversionStartTime: 77,
        mCollisionState: 0x102,
        mIsCommandable: true,
        mIsBuilt: true,
        mOpacity: 0.5,
        mIsCloaked: true,
        mNumAreaEffects: 2,
        mGarrisonPopulation: 5,
        mIsPaidFor: true,
        mGateDirection: 1,
        mOpenFraction: 0.25,
        mGrowth: 2.0,
        mNumAttackers: 3,
        mPowerRegenTimer: 600,
        mIsCloakable: true,
        mInitialContactHeading: 1.5,
        mExperience: 12,
        mIsFoundation: true,
        mFormationRank: 2,
        mWaterState: 1,
        mCloaked: 15,
        mCamouflageTimer: 8,
        mIsSpecialAttack: true,
        mDisabledReason: 4,
        mPlanetID: 3,
        mSight: 1.0,
        mU32C: 99,
        mLastHitPoints: 25,
        mFlightTime: 0,
        mPower: 50,
        ..Default::default()
    };
    (rts, unit, cx)
}

const NOW: EeUnitsUnitSaveIn = EeUnitsUnitSaveIn { major: 0, minor: 0x118, live_state: 0, running_state: 0 };

fn saved(inp: &EeUnitsUnitSaveIn) -> File {
    let (rts, unit, cx) = records();
    let mut f = File::default();
    assert_eq!(unit_save(&mut f, &rts, &unit, inp), 0);
    assert_eq!(complex_save_rest(&mut f, &cx, inp), 0);
    f.log.clear();
    f
}

#[test]
fn a_load_reads_back_what_the_save_wrote() {
    let mut f = saved(&NOW);
    let (rts, _, cx) = records();
    let mut r2 = EeUnitsRtsUnitFields { mIsEditorSelected: true, ..Default::default() };
    let mut u2 = EeUnitsUnitFields::default();
    let mut c2 = EeUnitsComplexUnitFields::default();
    let base = unit_load(&mut f, &mut r2, &mut u2);
    assert_eq!(base, 0);
    assert_eq!(complex_load_rest(&mut f, &mut c2, &NOW, base), 0);
    assert_eq!(r2, EeUnitsRtsUnitFields { mIsEditorSelected: false, ..rts });
    assert_eq!((u2.mResourceType, u2.mResourceAmount), (2, 300));
    // the fractions' bits wait in the longs for FinishLoad: 50 / 100, 25 / 100, 50 / 100; a zero flight time 0
    assert_eq!(u2.mHitPoints as u32, 0.5f32.to_bits());
    assert_eq!(c2.mLastHitPoints as u32, 0.25f32.to_bits());
    assert_eq!(c2.mPower as u32, 0.5f32.to_bits());
    assert_eq!(c2.mFlightTime, 0);
    // every other saved member is back (the running state's exact counters are the C++ live section's)
    let expect = EeUnitsComplexUnitFields {
        mLastHitPoints: c2.mLastHitPoints,
        mPower: c2.mPower,
        mInitialContactHeading: cx.mInitialContactHeading,
        ..cx
    };
    assert_eq!(c2, expect);
    let u = f.loaded.as_ref().unwrap();
    let pending = u.pending_load_refs().unwrap();
    assert_eq!((pending.patrol_group, pending.last_resource), (502, 515));
    assert_eq!(crate::ids::HerdHandle::opt_raw(u.complex.mHerd), 512);
    assert!(f.data.is_empty());
    assert_eq!(f.sections, ["waypoints", "goals", "map"]);
}

#[test]
fn a_failed_read_goes_on_at_the_original_labels() {
    // the height fails: on at LoadFlags (the conversion start time is the next read), whose reads then run dry
    let full = saved(&NOW);
    // the reads before the height: the base unit's 6 and the unit's 4, the three queues' counts, the firing flag, the scale, the frame, the
    // collision tile's 2, the launcher class, the 5 part ids, the action and the turret count
    let height_at = 6 + 4 + 3 + 3 + 2 + 1 + 5 + 2 + 1;
    let mut f = File { data: full.data.clone(), fail_at: Some(height_at), ..Default::default() };
    let mut r2 = EeUnitsRtsUnitFields::default();
    let mut u2 = EeUnitsUnitFields::default();
    let mut c2 = EeUnitsComplexUnitFields::default();
    let base = unit_load(&mut f, &mut r2, &mut u2);
    complex_load_rest(&mut f, &mut c2, &NOW, base);
    // On height failure, the flags tail starts with conversion time.
    assert_eq!(f.log[height_at], "u32");
    assert_eq!(c2.mVelocity, 0.0);
    // EEUnit::Load failing: straight to LoadFinalVersions (no section)
    let mut f = File::default();
    let mut c3 = EeUnitsComplexUnitFields { mIsSpecialAttack: true, mSight: 2.0, ..Default::default() };
    let old = EeUnitsUnitSaveIn { major: 0, minor: 0xe0, ..Default::default() };
    assert_eq!(complex_load_rest(&mut f, &mut c3, &old, 7), 7);
    assert!(f.log.is_empty());
    assert!(!c3.mIsSpecialAttack && c3.mSight == 0.0 && c3.mPlanetID == 0);
}

#[test]
fn old_saves_take_their_eras_reads() {
    // 0x1b: the legacy flags instead of the opacity and the cloak; none of the late versions' reads
    let old = EeUnitsUnitSaveIn { major: 0, minor: 0x1b, ..Default::default() };
    let mut f = File::default();
    for _ in 0..400 {
        f.data.push_back((1, 0, 1));
    }
    let mut c = EeUnitsComplexUnitFields { mOpacity: 0.5, mFormationRank: 9, ..Default::default() };
    assert_eq!(complex_load_rest(&mut f, &mut c, &old, 0), 0);
    assert_eq!(c.mOpacity, 0.5);
    assert_eq!(c.mFormationRank, 9);
    assert!(!c.mIsCloaked && !c.mIsFoundation);
    assert!(!f.sections.contains(&"map"));
    // the RTS part up to 0.6 reads the same order as later (only its save differs)
    let mut f = saved(&EeUnitsUnitSaveIn { major: 0, minor: 0x118, ..Default::default() });
    let mut r = EeUnitsRtsUnitFields::default();
    assert_eq!(rts_load(&mut f, &mut r), 0);
    assert_eq!((r.mTileX, r.mTileY, r.mUnitID), (40, 41, 0x0300_0102));
}

/// a fraction's bits as a load leaves them in a `long` (its first four bytes)
fn held(fraction: f32) -> i32 {
    fraction.to_bits() as i32
}

#[test]
fn finish_load_turns_the_fractions_into_amounts() {
    let mut cx = crate::units::unit_fields::EeUnitsComplexUnitFields {
        mLastHitPoints: held(0.5),
        mFlightTime: held(0.0001),
        mGarrisonCount: held(0.0),
        mPower: held(0.333_333_34),
        ..Default::default()
    };
    let input = EeUnitsFinishLoadIn { max_hit_points: 125, flight_time: 1000, garrison_capacity: 10, power: 300 };
    finish_fractions(&mut cx, &input);
    // 62.5 truncated; 0.1 truncated to 0, then 1 (not a zero fraction); 0 stays 0; 100.000_01 truncated
    assert_eq!((cx.mLastHitPoints, cx.mFlightTime, cx.mGarrisonCount, cx.mPower), (62, 1, 0, 100));
}

#[test]
fn base_finish_load_waits_for_valid_class_and_player_stats() {
    use crate::ids::{ClassId, StatsHandle};
    use crate::units::step::UnitStep;
    use crate::world::{unit_class_upgrade::UnitClassUpgrade, Unit, UnitClass};
    let mut world = crate::World::new();
    let class = ClassId::new(4);
    let mut unit = Box::new(Unit::new(true));
    unit.unit.mUnitClass = Some(class);
    unit.unit.mHitPoints = held(0.5);
    let (id, handle) = world.units_mut().insert(unit, true);
    let stats = world.register_upgrade(UnitClassUpgrade::new(Some(class)));
    world.upgrade_mut(stats).unwrap().fields.mMaxHitPoints = 125;
    world.units_mut().get_mut(id).unwrap().unit.mStats = StatsHandle::from_u64(stats);
    UnitStep::new(&mut world, handle, false).finish_load();
    assert_eq!(world.units().get(id).unwrap().unit.mHitPoints, held(0.5));
    world.unit_classes_mut().insert(class, UnitClass::new());
    world.units_mut().get_mut(id).unwrap().unit.mStats = None;
    UnitStep::new(&mut world, handle, false).finish_load();
    assert_eq!(world.units().get(id).unwrap().unit.mHitPoints, held(0.5));
    world.units_mut().get_mut(id).unwrap().unit.mStats = StatsHandle::from_u64(stats);
    UnitStep::new(&mut world, handle, false).finish_load();
    assert_eq!(world.units().get(id).unwrap().unit.mHitPoints, 63);
}

#[test]
fn finish_load_rounds_the_units_hit_points() {
    let mut u = crate::units::unit_fields::EeUnitsUnitFields { mHitPoints: held(0.5), ..Default::default() };
    finish_hit_points(&mut u, 125);
    // 62.500_01 rounds to 63 (the truncating four give 62)
    assert_eq!(u.mHitPoints, 63);
    let mut u = crate::units::unit_fields::EeUnitsUnitFields { mHitPoints: held(0.001), ..Default::default() };
    finish_hit_points(&mut u, 100);
    assert_eq!(u.mHitPoints, 1);
}

#[test]
fn rts_load_normalizes_noncanonical_flag_bytes_before_views_read_them() {
    let mut f = File::default();
    f.data.extend([0, 0, 0, 2, 0, 255].map(|b| (0, 0, b)));
    let mut r = EeUnitsRtsUnitFields::default();
    assert_eq!(rts_load(&mut f, &mut r), 0);
    assert!(r.mIsQueuedForDelete);
    assert!(!r.mIsEditorSelected);
    assert!(r.mIsValid);
}

/// Supply a hand-edited save to the real loader before passing the flag to
/// view fixtures. Writing a noncanonical byte into a Rust bool is invalid.
pub(crate) fn loaded_built_flag(true_byte: u8) -> bool {
    let mut file = saved(&NOW);
    for (_, _, byte) in &mut file.data {
        if *byte == 1 {
            *byte = true_byte;
        }
    }
    let mut rts = EeUnitsRtsUnitFields::default();
    let mut unit = EeUnitsUnitFields::default();
    let mut complex = EeUnitsComplexUnitFields::default();
    let base = unit_load(&mut file, &mut rts, &mut unit);
    assert_eq!(base, 0);
    assert_eq!(complex_load_rest(&mut file, &mut complex, &NOW, base), 0);
    complex.mIsBuilt
}

#[test]
fn path_marker_partial_reads_and_early_failure() {
    let mut f = File::default();
    f.data.push_back((0, 0, 1));
    assert_eq!(pending_path(&mut f, || (0, [1, 2])), (0, None));
    f.data.push_back((0, 0, 0));
    assert_eq!(pending_path(&mut f, || (4, [7, 0])), (4, Some([7, 0])));
    assert_eq!(pending_path(&mut f, || panic!("tile after short read")), (1, Some([0, 0])));
}
#[test]
fn queue_load_stops_before_overflow_after_failure() {
    let mut f = File::default();
    f.data.push_back((3, 0, 0));
    let mut ids = Vec::new();
    let status = load_queues(&mut f, |_, index| {
        ids.push(index);
        if index == 1 {
            5
        } else {
            0
        }
    });
    assert_eq!(status, 5);
    assert_eq!(ids, [0, 1]);
}
#[test]
fn scenario_scale_and_action_resolution() {
    assert_eq!(saved_scale(2.0, true, || Some(1.25)), 1.25);
    assert_eq!(saved_scale(2.0, false, || panic!("no class needed")), 2.0);
    assert_eq!(saved_scale(0.0, false, || None), 1.0);
    assert_eq!(saved_action(0, |id| id == 0), Some(5000));
    assert_eq!(saved_action(3, |_| false), None);
    assert_eq!(saved_action(7, |_| true), Some(7));
}
#[test]
fn loading_the_arena_reacquires_blocks_between_reads() {
    let h =
        crate::world::game_hooks::with_world_mut(|world| world.units_mut().insert(Box::new(Unit::new(true)), false).1);
    let mut f = saved(&NOW);
    assert_eq!(load_with(&mut f, &mut crate::units::eu_more::Game, h, 2, &NOW), 0);
    assert_eq!(
        crate::units::rec::with_unit(h, |u| (u.rts.mTileX, u.unit.mResourceAmount, u.complex.mHeight)),
        Some((40, 300, 1.25))
    );
}

#[test]
fn queue_load_detaches_the_owner_and_distinguishes_an_extra_section() {
    use crate::units::goals::EeUnitsGoalQueue;
    let mut world = crate::World::new();
    let (_, unit) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let u = world.units_mut().get_by_handle_mut(unit).unwrap();
    u.push_owned_goal_queue(Box::new(EeUnitsGoalQueue { unit, goals: vec![57, 91], ..Default::default() }));
    let old = TakeSavedQueue(0).apply(&mut world, unit).unwrap();
    assert_eq!(old.goals, [57, 91]);
    let current = world.units().get_by_handle(unit).unwrap().owned_goal_queue(0).unwrap();
    assert!(current.goals.is_empty());
    assert_eq!(current.unit, unit);
    assert!(TakeSavedQueue(1).apply(&mut world, unit).is_none());
    assert!(TakeSavedQueue(0).apply(&mut world, 0).is_none());
}

#[test]
fn load_depth_edits_only_the_requested_blocks_in_the_supplied_arena() {
    for depth in 0..=2 {
        let mut world = crate::World::new();
        let (id, handle) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let before = world.units().get(id).unwrap();
        let (amount, height) = (before.unit.mResourceAmount, before.complex.mHeight);
        let mut file = saved(&NOW);
        assert_eq!(load_with(&mut file, &mut world, handle, depth, &NOW), 0);
        let after = world.units().get(id).unwrap();
        assert_eq!(after.rts.mTileX, 40);
        assert_eq!(after.unit.mResourceAmount, if depth >= 1 { 300 } else { amount });
        assert_eq!(after.complex.mHeight, if depth == 2 { 1.25 } else { height });
    }
}
