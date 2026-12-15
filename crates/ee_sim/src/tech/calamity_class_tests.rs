use super::*;
use crate::tech::calamity_cast::{EeCalamityCast, EeCalamityCastMode};

fn data(class_enum: i32) -> EeCalamityData {
    EeCalamityData { mClassEnum: class_enum, ..EeCalamityData::default() }
}

fn media(present: u32, duration: [u32; 4]) -> EeCalamityClassMedia {
    EeCalamityClassMedia { present, duration, ..EeCalamityClassMedia::default() }
}

#[test]
fn the_db_record_is_236_bytes_with_the_cpp_offsets() {
    assert_eq!(std::mem::size_of::<EeCalamityData>(), 236);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mFloatParam1), 0x64);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mClassEnum), 0x84);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mGraphicEffectID1), 0x94);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mUnitClassIndex), 0xb0);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mIntParam6), 0xc8);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mBoolParam1), 0xcd);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mIsCastByAllSelected), 0xd0);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mSoundID), 0xd4);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mNameID), 0xe4);
    assert_eq!(std::mem::offset_of!(EeCalamityData, mUnusedClassFlag), 0xe8);
}

#[test]
fn the_base_fields_and_the_class_flag() {
    let mut d = data(kind::FIRE);
    d.mLifeTime = 30000;
    d.mUnitSet = 7;
    d.mCost = 250;
    d.mRange = 2.5; // lrintf: half to even
    d.mIsBlockedByImmunity = true;
    d.mNameID = 9;
    d.mID = 140;
    d.mUnusedClassFlag = true;
    let mut f = EeCalamityClassFields::default();
    initialize_base(&mut f, &d);
    assert_eq!(f.mClassEnum, 10);
    assert_eq!(f.mLifeTime, 30000.0);
    assert_eq!((f.mUnitSet, f.mCost, f.mRange), (7, 250, 2));
    assert!(f.mIsBlockedByImmunity && !f.mIsCastByAllSelected && f.mB24);
    assert_eq!((f.mNameID, f.mID, f.mClassFlags), (9, 140, 4));
    assert_eq!(class_flags(kind::PLAGUE), 1);
    assert_eq!(class_flags(kind::LEPROSY), 2);
    assert_eq!(class_flags(kind::AE_EXTRA_DAMAGE), 0x40);
    assert_eq!(class_flags(kind::AE_MIND_CONTROL), 0x80);
    assert_eq!(class_flags(kind::SPECIAL_ATTACK), 4);
    assert_eq!(class_flags(kind::TIME_WARP), 0);
}

#[test]
fn the_get_modes_and_their_tests() {
    assert_eq!(get_mode(kind::EARTHQUAKE, 0), Fetch::Always);
    assert_eq!(get_mode(kind::FIRE, 0), Fetch::Positive);
    assert_eq!(get_mode(kind::TIME_WARP, 3), Fetch::Nonzero);
    assert_eq!(get_mode(kind::TIME_WARP, 5), Fetch::Always);
    assert_eq!(get_mode(kind::LINE_OF_SIGHT, 4), Fetch::Never);
    assert_eq!(get_mode(kind::AREA_EFFECT, 6), Fetch::Never);
    assert!(Fetch::Always.accepts(0));
    assert!(!Fetch::Nonzero.accepts(0) && Fetch::Nonzero.accepts(-1));
    assert!(!Fetch::Positive.accepts(-1) && Fetch::Positive.accepts(1));
    assert!(!Fetch::Never.accepts(5));
}

#[test]
fn the_earthquake_fill() {
    let mut d = data(kind::EARTHQUAKE);
    d.mFloatParam1 = 0.25;
    d.mFloatParam2 = 0.5;
    d.mQuakeMinimumStrength = 0.75;
    d.mQuakeStrength = 1.0;
    d.mIntParam1 = 3;
    d.mIntParam2 = 11;
    d.mIntParam3 = 12;
    d.mIntParam4 = 7;
    d.mIntParam5 = 500;
    d.mIntParam6 = 6;
    let mut m = media(3, [3000, 250, 0, 0]);
    m.size[0] = 9.0;
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &d, &m);
    assert_eq!(f.mRadius, 9.0);
    assert_eq!(f.mSourceSpeed, 250.0f32 * 0.01f32);
    assert_eq!(f.mFalloff, 1.0f32 / 3.0f32);
    assert_eq!(f.mShakeInterval, 1.0f32 / 7.0f32);
    assert_eq!(f.mDuration, 3000.0f32 * 0.001f32);
    assert_eq!(f.mSpeed, 9.0f32 / (3000.0f32 * 0.001f32));
    assert_eq!((f.mDamage, f.mShake, f.mTickTime, f.mCrackCount), (11, 12, 500, 6));
    assert_eq!((f.mMinimumFactor, f.mVolume, f.mQuakeMinimumFactor, f.mQuakeVolume), (0.25, 0.5, 0.75, 1.0));
}

#[test]
fn the_durations_and_their_defaults() {
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &data(kind::AREA_EFFECT), &media(0, [0; 4]));
    assert_eq!(f.mEffect1Duration, 600);
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &data(kind::AE_EXTRA_DAMAGE), &media(3, [400, 300, 0, 0]));
    assert_eq!((f.mEffect1Duration, f.mEffect2Time), (400, 700));
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &data(kind::AE_MIND_CONTROL), &media(3, [400, 300, 0, 0]));
    assert_eq!((f.mEffect1Duration, f.mEffect2Time), (400, 400));
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &data(kind::LOGIC_BOMB), &media(2, [0, 300, 0, 0]));
    assert_eq!((f.mEffectTime2, f.mEffectTime3), (600, 900));
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &data(kind::TELEPORT), &media(0, [0; 4]));
    assert_eq!(f.mHoldTime, 2000);
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &data(kind::TIME_WARP), &media(1, [800, 0, 0, 0]));
    assert_eq!((f.mDepartTime, f.mAwayTime), (800, 3000));
    let mut f = EeCalamityClassFields { mLifeTime: 5.0, ..Default::default() };
    fill(&mut f, &data(kind::CLOAKING), &media(1, [1234, 0, 0, 0]));
    assert_eq!(f.mLifeTime, 1234.0);
    let mut f = EeCalamityClassFields { mLifeTime: 5.0, ..Default::default() };
    fill(&mut f, &data(kind::CLOAKING), &media(0, [1234, 0, 0, 0]));
    assert_eq!(f.mLifeTime, 5.0);
}

#[test]
fn the_volcano_life_time_sums_as_unsigned_long() {
    let mut d = data(kind::VOLCANO);
    d.mIntParam4 = 3;
    d.mIntParam5 = 8;
    let mut m = media(7, [16_777_217, 0, 0, 0]);
    m.time1[0] = 2;
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &d, &m);
    assert_eq!(f.mLifeTime, 16_777_219u32 as f32);
    assert_eq!((f.mMinimumRadius, f.mMaximumRadius), (3.0, 8.0));
    let mut m = media(7, [u32::MAX, 0, 0, 0]);
    m.time1[0] = 2;
    fill(&mut f, &d, &m);
    #[cfg(windows)]
    assert_eq!(f.mLifeTime, 1.0);
}

#[test]
fn the_functors() {
    assert_eq!(functor_kind(kind::AREA_EFFECT), EE_CALAMITY_FUNCTOR_AREA);
    assert_eq!(functor_kind(kind::AE_EXTRA_DAMAGE), EE_CALAMITY_FUNCTOR_EXTRA_DAMAGE);
    assert_eq!(functor_kind(kind::AE_MIND_CONTROL), EE_CALAMITY_FUNCTOR_MIND_CONTROL);
    assert_eq!(functor_kind(kind::FIRE), EE_CALAMITY_FUNCTOR_FIRE);
    assert_eq!(functor_kind(kind::LEPROSY), EE_CALAMITY_FUNCTOR_LEPROSY);
    assert_eq!(functor_kind(kind::PLAGUE), EE_CALAMITY_FUNCTOR_PLAGUE);
    assert_eq!(functor_kind(kind::VOLCANO), EE_CALAMITY_FUNCTOR_NONE);
    let mut d = data(kind::PLAGUE);
    d.mIntParam1 = 4;
    d.mIntParam2 = 1000;
    d.mFloatParam1 = 3.5;
    d.mFloatParam2 = 0.1;
    let mut f = EeCalamityClassFields::default();
    fill(&mut f, &d, &media(0, [0; 4]));
    assert_eq!((f.mDamage, f.mSpreadTime, f.mRadius, f.mChance), (4, 1000, 3.5, 0.1));
}

#[test]
fn the_media_steps_keep_each_class_order() {
    use ClassAsset::*;
    let snapshot =
        |kind| ClassSnapshot { kind, effects: [1, 2, 3, 4], sounds: [5, 6], unit_class: 7, ..Default::default() };
    let assets = |kind| snapshot(kind).assets().collect::<Vec<_>>();
    let release = |kind| snapshot(kind).releases().collect::<Vec<_>>();
    assert_eq!(assets(kind::EARTHQUAKE), [Effect(2), Effect(1), Sound(5)]);
    assert_eq!(assets(kind::TELEPORT), [Effect(2), Effect(1), Sound(5), Sound(6)]);
    assert_eq!(assets(kind::HURRICANE), [Effect(2), Effect(3), Sound(5), Unit(7), Buttons(7)]);
    assert_eq!(assets(kind::METEOR_STORM), [Sound(5), Unit(7)]);
    assert_eq!(assets(kind::VOLCANO), [Effect(1), Effect(2), Effect(3), Effect(4), Sound(5), Unit(7), Buttons(7)]);
    assert!(assets(kind::LINE_OF_SIGHT).is_empty());
    assert!(release(kind::METEOR_STORM).is_empty());
    assert_eq!(release(kind::HURRICANE), [Release::Effect(2), Release::Effect(3), Release::Effect(1)]);
    assert_eq!(
        release(kind::VOLCANO),
        [Release::Sample(5), Release::Effect(1), Release::Effect(2), Release::Effect(3), Release::Effect(4)]
    );
    assert_eq!(release(kind::FIRE), [Release::Functor, Release::Effect(1), Release::Effect(2)]);
    assert_eq!(
        release(kind::AE_MIND_CONTROL),
        [Release::Effect(2), Release::Effect(1), Release::Effect(3), Release::Functor]
    );
}

#[test]
fn the_sound_modes() {
    assert_eq!(sound_mode(kind::EARTHQUAKE), Playback::Node);
    assert_eq!(sound_mode(kind::VOLCANO), Playback::Node);
    assert_eq!(sound_mode(kind::METEOR_STORM), Playback::AtTarget);
    assert_eq!(sound_mode(kind::TIME_WARP), Playback::Silent);
}

#[test]
fn the_runs_pass_the_sounds_each_class_passed() {
    let f = EeCalamityClassFields { mClassEnum: kind::PLAGUE as i32, mIsBlockedByImmunity: true, ..Default::default() };
    let m = media(EE_CALAMITY_MEDIA_SOUND | EE_CALAMITY_MEDIA_SECONDARY_SOUND | 1, [0; 4]);
    let r = run(&f, &m, Phase::Start);
    assert_eq!((r.sounds, r.params.flags, r.runs), (0, EE_CALAMITY_BLOCKED_BY_IMMUNITY, true));
    let f = EeCalamityClassFields { mClassEnum: kind::TIME_WARP as i32, ..Default::default() };
    let r = run(&f, &media(EE_CALAMITY_MEDIA_SOUND | 1, [0; 4]), Phase::Stop);
    assert_eq!(r.sounds, EE_CALAMITY_RUN_SOUND);
    assert_eq!(r.params.flags, EE_CALAMITY_SOUND | EE_CALAMITY_EFFECT1);
    let f = EeCalamityClassFields { mClassEnum: kind::METEOR_STORM as i32, ..Default::default() };
    assert!(!run(&f, &media(EE_CALAMITY_MEDIA_SOUND, [0; 4]), Phase::Stop).runs);
    assert!(run(&f, &media(EE_CALAMITY_MEDIA_SOUND, [0; 4]), Phase::Update { elapsed: 0.0 }).runs);
}

#[test]
fn the_update_parameters() {
    let f = EeCalamityClassFields {
        mClassEnum: kind::HURRICANE as i32,
        mLifeTime: 60000.0,
        mDamage: 5,
        mTickTime: 250,
        mRadius: 4.0,
        ..Default::default()
    };
    let mut m = media(1 | EE_CALAMITY_MEDIA_SOUND, [1500, 0, 0, 0]);
    m.size[1] = 2.5;
    let r = run(&f, &m, Phase::Update { elapsed: 0.0 });
    assert_eq!(r.params.flags, EE_CALAMITY_SOUND | EE_CALAMITY_EFFECT1);
    assert_eq!((r.params.storm_delay, r.params.storm_damage, r.params.storm_tick_time), (1500, 5, 250));
    assert_eq!((r.params.storm_radius, r.params.lifetime, r.params.class_enum), (4.0, 60000.0, 4));
    let r = run(&f, &m, Phase::Start);
    assert_eq!(r.params.start_size, 2.5);
    let f = EeCalamityClassFields {
        mClassEnum: kind::AE_EXTRA_DAMAGE as i32,
        mEffect1Duration: 400,
        mEffect2Time: 700,
        ..Default::default()
    };
    let r = run(&f, &media(2, [0; 4]), Phase::Update { elapsed: 0.0 });
    assert_eq!((r.params.flags, r.params.area_delay, r.params.area_time2), (EE_CALAMITY_EFFECT2, 400, 700));
    let f = EeCalamityClassFields {
        mClassEnum: kind::MORALE as i32,
        mPositive: true,
        mEffectDuration: 9,
        ..Default::default()
    };
    assert_eq!(run(&f, &media(1, [0; 4]), Phase::Start).params.flags, EE_CALAMITY_EFFECT1 | EE_CALAMITY_POSITIVE);
    assert_eq!(run(&f, &media(1, [0; 4]), Phase::Update { elapsed: 0.0 }).params.morale_delay, 9);
    let f = EeCalamityClassFields {
        mClassEnum: kind::EARTHQUAKE as i32,
        mSourceSpeed: 2.5,
        mDamage: 3,
        ..Default::default()
    };
    let mut m = media(0, [0; 4]);
    m.quake_damage_factor = 1.5;
    assert_eq!(run(&f, &m, Phase::Stop).params.quake_source_speed, 2.5);
    let r = run(&f, &m, Phase::Update { elapsed: 0.0 });
    assert_eq!((r.params.quake_damage, r.params.quake_damage_factor, r.params.quake_source_speed), (3, 1.5, 0.0));
}

#[test]
fn the_resets() {
    let mut r = EeCalamityReset { bool1: true, bool2: true, ..Default::default() };
    reset(kind::TELEPORT, &mut r);
    assert!(!r.bool1 && !r.bool2);
    let mut r = EeCalamityReset { int1: 5, ..Default::default() };
    reset(kind::FIRE, &mut r);
    assert!(r.create_helper);
    reset(kind::HURRICANE, &mut r);
    assert_eq!(r.int1, 0);
    let mut r = EeCalamityReset {
        has_target: true,
        target_tile_x: 4,
        target_tile_y: 6,
        target_hit_points: 10,
        bool1: true,
        float1: 3.0,
        ..Default::default()
    };
    reset(kind::TIME_WARP, &mut r);
    assert_eq!((r.tile_x, r.tile_y, r.bool1, r.bool2, r.float1), (4, 6, false, false, 0.0));
    let mut r =
        EeCalamityReset { has_target: true, target_tile_x: -10000, target_hit_points: 10, ..Default::default() };
    reset(kind::TIME_WARP, &mut r);
    assert_eq!((r.int2, r.bool1, r.bool2), (-1, true, true));
    let mut r = EeCalamityReset { float1: 2.0, ..Default::default() };
    reset(kind::TIME_WARP, &mut r);
    assert_eq!((r.int2, r.bool1, r.float1), (0, false, 0.0));
}

#[test]
fn the_cast_questions() {
    assert!(targets_by_functor(kind::FIRE) && targets_by_functor(kind::PLAGUE) && !targets_by_functor(kind::MORALE));
    let mut cast = EeCalamityCast {
        mode: EeCalamityCastMode::Base,
        class_enum: 0,
        x: 0,
        y: 0,
        cost: 0,
        radius: 0,
        area: 0,
        space_terrain: 0,
        check: false,
        has_caster: false,
        blocked_by_immunity: false,
        over_water: false,
    };
    let f = EeCalamityClassFields {
        mClassEnum: kind::HURRICANE as i32,
        mOverWater: true,
        mArea: 3,
        mUnitClassIndex: 77,
        ..Default::default()
    };
    assert_eq!(cast_fields(&f, &mut cast, 9), 77);
    assert!(cast.over_water && cast.area == 3 && cast.space_terrain == 0);
    let f = EeCalamityClassFields { mClassEnum: kind::LEPROSY as i32, mRadiusTiles: 5, ..Default::default() };
    assert_eq!(cast_fields(&f, &mut cast, 9), 0);
    assert_eq!(cast.radius, 5);
    let f = EeCalamityClassFields { mClassEnum: kind::METEOR_STORM as i32, ..Default::default() };
    cast_fields(&f, &mut cast, 9);
    assert_eq!(cast.space_terrain, 9);
}

#[test]
fn every_kind_has_its_subclass_base() {
    // the twenty EECC* classes' bases (ee/EECC*.h as they were): global, location, unit
    for k in [23, 25] {
        assert_eq!(target_kind(k), EE_CALAMITY_TARGET_GLOBAL, "kind {k}");
    }
    for k in [3, 4, 8, 9, 15, 16, 17, 19, 24, 26] {
        assert_eq!(target_kind(k), EE_CALAMITY_TARGET_LOCATION, "kind {k}");
    }
    for k in [7, 10, 13, 14, 18, 20, 21, 22] {
        assert_eq!(target_kind(k), EE_CALAMITY_TARGET_UNIT, "kind {k}");
    }
    for k in [-1, 0, 1, 2, 5, 6, 11, 12, 27, 30] {
        assert_eq!(target_kind(k), EE_CALAMITY_TARGET_NONE, "kind {k}");
    }
}
