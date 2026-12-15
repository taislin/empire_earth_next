use super::*;
use crate::ids::{ClassId, StatsHandle};
use crate::units::uu_line::tests::Mock;
use crate::world::{unit_class_upgrade::UnitClassUpgrade, UnitClass};

#[test]
fn tags_are_first_letter_low() {
    assert_eq!(TAG_CBBP, 0x5042_4243);
    assert_eq!(TAG_CBCH & 0xff, u32::from(b'C'));
    assert_eq!(TAG_CBAP >> 24, u32::from(b'P'));
}

#[test]
fn ballistic_high_arc_over_walls_needs_animation_8() {
    let mut m = Mock::recording();
    let a = m.unit(1);
    let id = ClassId::new(1);
    let mut class = UnitClass::new();
    class.links.mProjectileClass = Some(id);
    class.fields.mAcceleration = 1.;
    m.world.unit_classes_mut().insert(id, class);
    m.edit(a).unit.mUnitClass = Some(id);
    let mut stats = UnitClassUpgrade::new(Some(id));
    stats.fields.mLaunchSpeed = 10.;
    stats.fields.mCanFireOverWalls = true;
    let handle = m.world.register_upgrade(stats);
    m.edit(a).complex.mIsFiringHigh = true;
    m.edit(a).complex.mAnimation = 8;
    let (reached, angle) = ballistic_pitch(&mut m, a, handle, [0.; 3], [3., 0., 0.]);
    let i = EeCombatBallisticIn {
        from_x: 0.0,
        from_y: 0.0,
        from_z: 0.0,
        to_x: 3.0,
        to_y: 0.0,
        to_z: 0.0,
        speed: 10.0,
        acceleration: 1.0,
        high: 1,
    };
    let out = ballistic(&i);
    assert_eq!((reached, angle), (out.reached != 0, out.angle));
    assert_eq!(m.records[0].tag, TAG_CBBP);
    assert_eq!(m.records[0].data.len(), 9 * 4 + 8);
    m.edit(a).complex.mAnimation = 7;
    ballistic_pitch(&mut m, a, handle, [0.; 3], [3., 0., 0.]);
    assert_eq!(&m.records[1].data[32..36], &0_i32.to_le_bytes());
    m.world.class_mut(id).unwrap().fields.mShootsHigh = true;
    ballistic_pitch(&mut m, a, handle, [0.; 3], [3., 0., 0.]);
    assert_eq!(&m.records[2].data[32..36], &1_i32.to_le_bytes());
}

#[test]
fn can_heal_asks_the_set_only_in_range() {
    let mut m = Mock::recording();
    let a = m.unit(1);
    let b = m.unit(2);
    let id = ClassId::new(2);
    let mut class = UnitClass::new();
    class.fields.mUnitType = 7;
    class.fields.mHealThreshold = 0.9;
    m.world.unit_classes_mut().insert(id, class);
    let mut stats = UnitClassUpgrade::new(Some(id));
    stats.fields.mWonderUnitSet = 2;
    stats.fields.mMaxHitPoints = 100;
    let handle = m.world.register_upgrade(stats);
    for u in [a, b] {
        m.edit(u).unit.mUnitClass = Some(id);
        m.edit(u).unit.mStats = StatsHandle::from_u64(handle);
    }
    m.edit(b).unit.mHitPoints = 10;
    m.edit(b).complex.mIsBuilt = true;
    assert!(!can_heal_target(&mut m, a, b));
    let mut row = [0u8; 184];
    for _ in 0..2 {
        crate::app::unit_sets::load_record_in(&mut m.world, &row);
    }
    row[0x68] = 2;
    row[0x8c] = 7;
    crate::app::unit_sets::load_record_in(&mut m.world, &row);
    assert!(can_heal_target(&mut m, a, b));
    let w: Vec<i32> = m.records[1].data.as_chunks::<4>().0.iter().copied().map(i32::from_le_bytes).collect();
    assert_eq!(w, [1, 1, 10, 100, 0.9_f32.to_bits() as i32, 0, 1, 1, 1, 1]);
    m.edit(b).complex.mIsBuilt = false;
    assert!(!can_heal_target(&mut m, a, b));
}

#[test]
fn attach_point_walks_the_chain_at_sound_frame_0() {
    let mut m = Mock::recording();
    let a = m.unit(1);
    m.tag(30);
    let tag = m.tag(50);
    m.edit(a).complex.mWeaponTagPoint = 1;
    m.steps = 1;
    approach_attach_point(&mut m, a);
    assert_eq!(m.chains, [(tag, 7)]);
    assert_eq!(m.records[0].tag, TAG_CBAP);
    approach_attach_point(&mut m, a);
    assert_eq!(m.chains.len(), 1);
}
