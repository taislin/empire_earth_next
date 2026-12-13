//! `EEUnitClass`'s bodies over its C++ members (the units' lane, round 6; were EEUnitClass.cpp): `Heal`,
//! `UpdateBuilding`, `UpdateAnimal`, `RefreshSound`, `CreateDeathUnit`. Every C++ statement of the originals is one
//! operation of [`UcHost::uc`] (the game's: `ee_units_uc_host`, EEUnitClass.cpp, one statement a case), asked in
//! the original's order; the choices, loops and arithmetic are here. `class` is the `EEUnitClass*` the body runs on
//! (its virtuals dispatch on it), `unit` the `EEComplexUnit*` it is given, `a` an object, `b`, `c` values, `f`
//! floats in and out.

// ---- the statements (`op`; the answer)
/// `GetGoal()` as a heal goal (`EEHealGoalCast`; 0: none)
pub const EE_UNITS_UC_HEAL_GOAL: i32 = 1;
/// `unit->DropPath()`
pub const EE_UNITS_UC_DROP_PATH: i32 = 2;
/// `EECombatHealInRange(unit, heal goal a's GetHealTarget())`
pub const EE_UNITS_UC_HEAL_IN_RANGE: i32 = 3;
/// `unit->SetAnimation(b, -1, 0)`
pub const EE_UNITS_UC_SET_ANIMATION: i32 = 4;
/// `unit->mUnitClass->mHealEffect`
pub const EE_UNITS_UC_HEAL_EFFECT: i32 = 5;
/// effect `a`'s `mKind`
pub const EE_UNITS_UC_EFFECT_KIND: i32 = 6;
/// `CreateEffectBetweenUnits(unit, heal goal b's GetHealTarget(), effect a, &the handle) != 0`
pub const EE_UNITS_UC_HEAL_BETWEEN: i32 = 7;
/// `CreateUnitEffect(heal goal b's GetHealTarget(), effect a, &the handle, false, 0, 0) != 0`
pub const EE_UNITS_UC_HEAL_ON_TARGET: i32 = 8;
/// `unit->mHealEffect.mValue`
pub const EE_UNITS_UC_HEAL_HANDLE: i32 = 9;
/// `unit->mHealEffect.mValue = b`
pub const EE_UNITS_UC_SET_HEAL_HANDLE: i32 = 10;
/// `unit->mIsDisabled`
pub const EE_UNITS_UC_DISABLED: i32 = 11;
/// `unit->mHitPoints`
pub const EE_UNITS_UC_HIT_POINTS: i32 = 12;
/// `unit->mProductionTime`
pub const EE_UNITS_UC_PRODUCTION_TIME: i32 = 13;
/// `gInCinematic`
pub const EE_UNITS_UC_IN_CINEMATIC: i32 = 14;
/// `gPhysics->mTickTimeMs`
pub const EE_UNITS_UC_TICK_MS: i32 = 15;
/// `unit->mPlayer->mInstantBuild`
pub const EE_UNITS_UC_INSTANT_BUILD: i32 = 16;
/// `unit->mPlayer->mTechnologies->Get(unit->mCurrentResearch)->mData->mMakesUnit`
pub const EE_UNITS_UC_RESEARCH_MAKES_UNIT: i32 = 17;
/// `gUnitClassTable[unit->mPlayer->mTechnologies->Get(unit->mCurrentResearch)->mData->mUnitClass]`
pub const EE_UNITS_UC_RESEARCH_CLASS: i32 = 18;
/// class `a`'s `IsLandBuilding()`
pub const EE_UNITS_UC_IS_LAND_BUILDING: i32 = 19;
/// `class->ProduceUnit(unit, class a, true)`
pub const EE_UNITS_UC_PRODUCE_UNIT: i32 = 20;
/// `unit->mPlayer->mTechnologies->Research(unit->mCurrentResearch, unit)`
pub const EE_UNITS_UC_RESEARCH: i32 = 21;
/// `unit->PlayEffect(100000)`
pub const EE_UNITS_UC_PLAY_NO_EFFECT: i32 = 22;
/// `unit->UpdateOrbitals()`
pub const EE_UNITS_UC_UPDATE_ORBITALS: i32 = 24;
/// `class->UpdateCamouflageTimer(unit)`
pub const EE_UNITS_UC_UPDATE_CAMOUFLAGE_TIMER: i32 = 25;
/// `class->UpdateEffects(unit)`
pub const EE_UNITS_UC_UPDATE_EFFECTS: i32 = 26;
/// `unit->mCommand != NULL ? unit->mCommand->mType : 0`
pub const EE_UNITS_UC_COMMAND_KIND: i32 = 27;
/// `unit->UpdateRottingAwayTime()`
pub const EE_UNITS_UC_UPDATE_ROTTING: i32 = 28;
/// unit `a`'s `mNextPart` (0: the unit's)
pub const EE_UNITS_UC_NEXT_PART: i32 = 29;
/// `unit->ContinueProduction()`
pub const EE_UNITS_UC_CONTINUE_PRODUCTION: i32 = 31;
/// `unit->mPhysicalModel.GetFrame()`
pub const EE_UNITS_UC_FRAME: i32 = 33;
/// `class->mPhysicsModel != NULL`
pub const EE_UNITS_UC_HAS_PHYSICS_MODEL: i32 = 35;
/// `unit->GetTileX()`
pub const EE_UNITS_UC_TILE_X: i32 = 36;
/// `class->mPhysicsModel->Step(unit)`
pub const EE_UNITS_UC_PHYSICS_STEP: i32 = 37;
/// `unit->UpdateReloadTimer()`
pub const EE_UNITS_UC_UPDATE_RELOAD_TIMER: i32 = 38;
/// `unit->UpdateTargetSearchTimer()`
pub const EE_UNITS_UC_UPDATE_TARGET_SEARCH_TIMER: i32 = 39;
/// `unit->GetCommandType()`
pub const EE_UNITS_UC_COMMAND_TYPE: i32 = 42;
/// `unit->UpdateResourcesRotting()`
pub const EE_UNITS_UC_UPDATE_RESOURCES_ROTTING: i32 = 44;
/// `class->UpdateDone(unit)`
pub const EE_UNITS_UC_UPDATE_DONE: i32 = 45;
/// `unit->mSound != NULL`
pub const EE_UNITS_UC_HAS_SOUND: i32 = 46;
/// `UIsNone32(gSoundManager->GetInstanceID(unit->mSound))`
pub const EE_UNITS_UC_SOUND_NONE: i32 = 47;
/// `gPhysics->mNumTicksDone`
pub const EE_UNITS_UC_TICKS_DONE: i32 = 48;
/// `unit->mUnitID`
pub const EE_UNITS_UC_UNIT_ID: i32 = 49;
/// `unit->mPhysicalModel.Intersects(gViewport, gOrthographicView)`
pub const EE_UNITS_UC_IN_VIEW: i32 = 50;
/// `gSoundManager->GetSampleID(unit->mSound)`
pub const EE_UNITS_UC_SOUND_SAMPLE: i32 = 51;
/// `unit->GetModel()->mSounds1[unit->GetAnimation()]`
pub const EE_UNITS_UC_MODEL_SOUND1: i32 = 52;
/// `unit->GetModel()->mSounds2[unit->mAnimation]`
pub const EE_UNITS_UC_MODEL_SOUND2: i32 = 53;
/// sound `a`'s `mSampleID`
pub const EE_UNITS_UC_SAMPLE_ID: i32 = 54;
/// `class->GetSoundParameters(unit, sound a, &f[0], &f[1], &f[2])`
pub const EE_UNITS_UC_SOUND_PARAMETERS: i32 = 55;
/// `gSoundManager->SetSoundParameters(unit->mSound, f[0], f[1], f[2])`
pub const EE_UNITS_UC_SET_SOUND_PARAMETERS: i32 = 56;
/// `class->mDeathSpawnClass`
pub const EE_UNITS_UC_DEATH_SPAWN_CLASS: i32 = 57;
/// `unit->mContainer`
pub const EE_UNITS_UC_CONTAINER: i32 = 58;
/// unit `a`'s location's X, Y, Z into `f[0..3]`
pub const EE_UNITS_UC_LOCATION: i32 = 59;
/// unit `a`'s `GetTileX()`
pub const EE_UNITS_UC_UNIT_TILE_X: i32 = 60;
/// unit `a`'s `GetTileY()`
pub const EE_UNITS_UC_UNIT_TILE_Y: i32 = 61;
/// `class a->CreateUnit(b, c, unit->mPlayer->GetPlayerID(), false, NULL)->GetComplexUnit()`
pub const EE_UNITS_UC_CREATE_UNIT: i32 = 62;
/// `EEUGRust::NewAttackGround(f[0..3], false)`
pub const EE_UNITS_UC_NEW_ATTACK_GROUND: i32 = 63;
/// complex unit `a`'s `SetVelocity(0.0f)`
pub const EE_UNITS_UC_STOP: i32 = 64;
/// complex unit `a`'s `SetOwner(unit)`
pub const EE_UNITS_UC_SET_OWNER: i32 = 66;
/// complex unit `a`'s `SetProjectileStart(f[0..3])`
pub const EE_UNITS_UC_SET_PROJECTILE_START: i32 = 67;
/// complex unit `a`'s `SetGoal(goal b, 0, 0)`
pub const EE_UNITS_UC_SET_GOAL: i32 = 68;
/// complex unit `a`'s `StartAction(b)`
pub const EE_UNITS_UC_START_ACTION: i32 = 69;
/// complex unit `a`'s `mUnitClass->ActionChanged(a)`
pub const EE_UNITS_UC_ACTION_CHANGED: i32 = 70;
/// complex unit `a`'s `mUnitClass->mMuzzleFlashEffect`
pub const EE_UNITS_UC_MUZZLE_FLASH: i32 = 71;
/// `gEffectManager->CreatePlacedEffect(f[0..3], effect a, NULL)`
pub const EE_UNITS_UC_PLACED_EFFECT: i32 = 72;
/// `the handle.mValue = 0` (Heal's local handle, the host's)
pub const EE_UNITS_UC_RESET_HANDLE: i32 = 73;
/// `the handle.mValue`
pub const EE_UNITS_UC_HANDLE: i32 = 74;

// ---- the bodies (`ee_units_uc_body`'s `what`)
pub const EE_UNITS_UC_DO_HEAL: i32 = 1;
pub const EE_UNITS_UC_DO_UPDATE_BUILDING: i32 = 2;
pub const EE_UNITS_UC_DO_UPDATE_ANIMAL: i32 = 3;
pub const EE_UNITS_UC_DO_REFRESH_SOUND: i32 = 4;
pub const EE_UNITS_UC_DO_CREATE_DEATH_UNIT: i32 = 5;

/// The effect kinds `Heal` draws between the healer and its target, and those it puts on the target.
const HEAL_BETWEEN_KINDS: [u32; 5] = [0x14, 0x16, 0x21, 0x26, 0x40];
const HEAL_ON_TARGET_KINDS: [u32; 24] = [
    2, 3, 4, 5, 6, 7, 8, 9, 0xa, 0xd, 0xe, 0xf, 0x10, 0x12, 0x1e, 0x23, 0x24, 0x27, 0x28, 0x29, 0x2b, 0x2c, 0x3a, 0x3b,
];
/// `kActionAttackEnemyUnit`, `kActionAttackLocation`, `kActionWaitForReload`, `kActionResourcesRotting`,
/// `kActionUnitRotting`, `kActionAdvance`
const ACTION_ATTACK_ENEMY_UNIT: i64 = 2001;
const ACTION_ATTACK_LOCATION: i64 = 2002;
const ACTION_WAIT_FOR_RELOAD: i64 = 2021;
const ACTION_RESOURCES_ROTTING: i64 = 6001;
const ACTION_UNIT_ROTTING: i64 = 6002;
const ACTION_ADVANCE: i64 = 10003;

/// Immutable inputs used before the first physics or production callback.
/// Later statements must re-read any state those callbacks can change.
#[derive(Clone, Copy)]
pub struct UnitTick {
    pub(super) frame: i64,
    pub(super) on_map: bool,
    alive: bool,
    disabled: bool,
    standing_foundation: bool,
    production: i32,
}

impl UnitTick {
    pub(super) fn read(u: &crate::world::Unit) -> Self {
        let cx = &u.complex;
        let complex = crate::units::kinds::EE_UNIT_OBJECT_KINDS[u.rts.mObjectKind.mValue as usize]
            & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT
            != 0;
        Self {
            frame: i64::from(u.physical_model.frame),
            on_map: u.rts.mTileX != -10000,
            alive: u.unit.mHitPoints > 0,
            disabled: cx.mIsDisabled,
            standing_foundation: complex && cx.mIsFoundation && cx.mCurrentPhysicsAction != 2,
            production: cx.mProductionTime,
        }
    }
    pub(super) fn read_and_remember(u: &mut crate::world::Unit) -> Self {
        let start = Self::read(u);
        u.complex.mLastHitPoints = u.unit.mHitPoints;
        start
    }

    /// Animals and priests save health immediately after reading the frame.
    /// Hosts without a unit arena still get the two individual statements.
    pub(super) fn remember(h: &mut (impl UcHost + ?Sized), class: u64, unit: u64) -> (i64, Option<Self>) {
        let mut out = None;
        h.uc_typed(UcTypedOp::TickStart { unit, remember: true, out: &mut out });
        let frame = out.map_or_else(
            || {
                let frame = h.uc(EE_UNITS_UC_FRAME, class, unit, 0, 0, 0, &mut [0.0; 4]);
                h.edit_unit(unit, UnitEdit::RememberHitPoints);
                frame
            },
            |t| t.frame,
        );
        (frame, out)
    }

    pub(super) fn snapshot(h: &mut (impl UcHost + ?Sized), unit: u64) -> Option<Self> {
        let mut out = None;
        h.uc_typed(UcTypedOp::TickStart { unit, remember: false, out: &mut out });
        out
    }
    pub(super) fn skip_armed(self) -> bool {
        self.alive && (self.disabled || self.standing_foundation)
    }
}

/// Typed host operations that pass Rust structs/matrices by reference instead of raw stack pointers.
pub enum UcTypedOp<'a> {
    CombatTimers {
        class: u64,
        unit: u64,
    },
    TickStart {
        unit: u64,
        remember: bool,
        out: &'a mut Option<UnitTick>,
    },
    AnimationInput {
        class: u64,
        unit: u64,
        out: &'a mut Option<crate::units::animate::EeUnitsAnimateIn>,
    },
    SetPhysical {
        class: u64,
        unit: u64,
        target: u64,
        matrix: &'a [[f32; 4]; 4],
    },
    Ripple {
        class: u64,
        unit: u64,
        matrix: &'a [[f32; 4]; 4],
    },
    Ballistic {
        class: u64,
        unit: u64,
        from: [f32; 3],
        to: [f32; 3],
        pitch: &'a mut f32,
    },
    Elevation {
        class: u64,
        unit: u64,
        input: &'a crate::combat::EeCombatElevationIn,
        out: &'a mut f32,
    },
    AirSound {
        class: u64,
        unit: u64,
        sound: u64,
        volume: &'a mut f32,
        pan: &'a mut f32,
        pitch: &'a mut f32,
    },
    AnimalId {
        class: u64,
        record: u64,
        out: &'a mut Option<i32>,
    },
    TurretTransform {
        class: u64,
        unit: u64,
        index: usize,
        out: &'a mut [[f32; 4]; 4],
    },
    WorldLine {
        class: u64,
        unit: u64,
        out: &'a mut ee_base::math::types::Ge3DLine,
    },
    ScaleTags {
        class: u64,
        unit: u64,
        list: u64,
        from_stats: bool,
        matrix: &'a mut ee_base::math::types::GeTransformation,
    },
    ProjectedTag {
        class: u64,
        unit: u64,
        list: u64,
        index: usize,
        cargo: Option<u64>,
        matrix: &'a ee_base::math::types::GeTransformation,
        out: &'a mut [f32; 3],
    },
    ClassFill {
        class: u64,
        record: u64,
        input: &'a crate::units::unit_class_fields::EeUnitsUnitClassFillIn,
    },
    UpdateUnitTile {
        class: u64,
        unit: u64,
        matrix: &'a [[f32; 4]; 4],
    },
    LocationMatrix {
        op: i32,
        class: u64,
        unit: u64,
        target: u64,
        out: &'a mut [[f32; 4]; 4],
    },
    AlignYaw {
        class: u64,
        unit: u64,
        target: u64,
        placement: &'a [[f32; 4]; 4],
        adjusted: &'a mut [[f32; 4]; 4],
    },
    BaseCreateAt {
        class: u64,
        unit: u64,
        m: [[f32; 4]; 4],
        player_flag: i64,
        creator: u64,
    },
    CreateUnitAt {
        op: i32,
        class: u64,
        unit: u64,
        target_class: u64,
        m: [[f32; 4]; 4],
        player: i64,
    },
    TurnGatePart {
        class: u64,
        unit: u64,
        m: &'a mut [[f32; 4]; 4],
        direction: i64,
        index: i64,
    },
    UnloadById {
        class: u64,
        unit: u64,
        m: &'a [[f32; 4]; 4],
        cargo_id: i64,
    },
}

/// Inline unit changes. Each edit targets a single unit and finishes before
/// the next host call, which may change the unit, its class or its stats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnitEdit {
    Transform([[f32; 4]; 4]),
    CopyTransform(u64),
    Position(f32, f32, Option<f32>),
    KeepMapPosition,
    AdvanceOrbitals(f32),
    AdvanceWheels(f32),
    ModelFrame(u32),
    ModelScale(f32),
    Color(ee_base::math::types::GeColor),
    Collidable(bool),
    Hideable(bool),
    Planet(u16),
    Command(Option<crate::ids::ActionHandle>),
    FireEffect(u32),
    ProductionTime(i32),
    RottingTime(i32),
    RegenerationTimer(i32),
    PhysicsAction(u32),
    DisableCommands,
    AnimationPaused(bool),
    AnimationTime(u32),
    NextFrame(i32),
    AnimationFrame { next: i32, fraction: f32 },
    TrailTimer(i32),
    RememberHitPoints,
    RememberMaxHitPoints,
    OwnLauncher,
    Launcher(u64),
    Height(f32),
    GateDirection(u32),
    GateAppearance { tinted: bool, direction: u32 },
    ExitingUnit(i32),
    Facing(u32),
    Tinted(bool),
    Power(i32),
    HealDelayFrom(u64),
    LoadoutFrom(u64),
    RestoreBehavior,
    ResourceFrom(u64),
    PowerFromClass,
    PowerFromStats,
    ClearReload,
    LaunchTimers,
    Velocity(f32),
    FullSpeed,
    FlightTime(i32),
    WorkTimer(i32),
    ClearResourceAmount,
    ConversionEffect(u32),
    ClearConversionStart,
    Cloaked(u32),
    GrowTime(u32),
    Contact(ee_base::math::types::Ge3DPoint),
    StartContact([f32; 3]),
    RaiseToCruise(u64),
    Opacity(f32),
    Orientation(ee_base::math::types::GeOrientation),
    AngularVelocity(ee_base::math::types::GeOrientation),
    Roll(f32),
    HealEffect(u32),
    CamouflageTimer(u32),
    ClearSpecial,
    WakeTimer(i32),
    TurretAngle(usize, f32),
}

impl UnitEdit {
    pub(crate) fn apply_in(self, world: &mut crate::World, handle: u64) -> Option<()> {
        let id = world.units().id_of_handle(handle)?;
        let u = world.units_mut().get_mut(id)?;
        let c = &mut u.complex;
        match self {
            Self::AdvanceWheels(tick_seconds) => {
                if c.mNumWheels == 0 {
                    return Some(());
                }
                let stats = u.unit.mStats?;
                let mut input = crate::units::cu_wheel::EeUnitsWheelIn {
                    scale: u.physical_model.scale,
                    mode: c.mCurrentPhysicsAction,
                    speed: c.mVelocity,
                    yaw: c.mAngularVelocity.yaw,
                    tick_seconds,
                    ..Default::default()
                };
                let fields = &world.upgrade(stats.raw_u64())?.fields;
                input.inverse_max_velocity = fields.mInverseMaxVelocity;
                input.inverse_max_angular_velocity = fields.mInverseMaxAngularVelocity;
                input.max_velocity = fields.mMaxVelocity;
                let c = &mut world.units_mut().get_mut(id)?.complex;
                for wheel in c.mWheels.iter_mut().take(c.mNumWheels as usize) {
                    input.angle = wheel.angle;
                    input.radius = wheel.radius;
                    wheel.angle = crate::units::cu_wheel::wheel_angle(&input);
                }
            }
            Self::AdvanceOrbitals(tick_seconds) => {
                for orb in c.mOrbitals.iter_mut().take(c.mNumOrbitals as usize) {
                    orb.angle = ee_base::math::um::advance_orbital(orb.angle, orb.speed, tick_seconds);
                }
            }
            Self::ResourceFrom(class) => {
                let fields = &world.unit_classes().by_handle(class)?.fields;
                let (kind, amount) = (fields.mResourceType as u32, fields.mResourceAmount);
                let dest = &mut world.units_mut().get_mut(id)?.unit;
                dest.mResourceType = kind;
                if kind != 0 {
                    dest.mResourceAmount = amount;
                }
            }
            Self::ClearReload => c.mReloadTimer = 0,
            Self::PowerFromStats => {
                let stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
                let current = c.mPower;
                let power = world.upgrade(stats).map_or(0, |s| s.fields.mPower);
                if current != power {
                    world.units_mut().get_mut(id)?.complex.mPower = power;
                }
            }
            Self::PowerFromClass => {
                let class = u.unit.mUnitClass?;
                let power = world.class(class)?.fields.mPower;
                world.units_mut().get_mut(id)?.complex.mPower = power;
            }
            Self::LaunchTimers => {
                let class = c.mLauncherClass?;
                let delay = world.class(class)?.fields.mMissileDelayTime;
                let fields = &mut world.units_mut().get_mut(id)?.complex;
                fields.mFlightTime = delay;
                fields.mCloaked = 300_000;
            }
            Self::Velocity(_) | Self::FullSpeed => {
                let stats = u.unit.mStats?;
                let fields = &world.upgrade(stats.raw_u64())?.fields;
                let speed = if let Self::Velocity(v) = self { v } else { fields.mMaxVelocity };
                let bc = fields.mBC;
                crate::units::cu_inline::set_velocity(&mut world.units_mut().get_mut(id)?.complex, bc, speed);
            }
            Self::FlightTime(t) => c.mFlightTime = t,
            Self::WorkTimer(t) => c.mWorkTimer = t,
            Self::ClearResourceAmount => u.unit.mResourceAmount = 0,
            Self::ConversionEffect(v) => c.mConversionEffect.mValue = v,
            Self::ClearConversionStart => c.mConversionStartTime = 0,
            Self::Cloaked(v) => c.mCloaked = v,
            Self::GrowTime(v) => c.mGrowTime = v,
            Self::Contact(p) => c.mInitialContactLocation = p,
            Self::StartContact([x, y, z]) => {
                let p = ee_base::math::types::Ge3DPoint { x, y, z };
                if c.mInitialContactLocation != p {
                    c.mInitialContactLocation = p;
                }
                if c.mInitialContactHeading != 0.0 {
                    c.mInitialContactHeading = 0.0;
                }
            }
            Self::RaiseToCruise(class) => {
                let cruise = world.unit_classes().by_handle(class)?.fields.mCruiseAltitude;
                let height = &mut world.units_mut().get_mut(id)?.complex.mHeight;
                if *height < cruise {
                    *height = cruise;
                }
            }
            Self::Opacity(v) => c.mOpacity = v,
            Self::Orientation(v) => c.mOrientation = v,
            Self::AngularVelocity(v) => c.mAngularVelocity = v,
            Self::Roll(v) => {
                if c.mF220 != v {
                    c.mF220 = v;
                }
            }
            Self::HealEffect(v) => c.mHealEffect.mValue = v,
            Self::CamouflageTimer(v) => c.mCamouflageTimer = v,
            Self::ClearSpecial => c.mIsSpecialAttack = false,
            Self::WakeTimer(v) => c.mWakeTimer = v,
            Self::TurretAngle(i, v) => c.mTurretAngles[i] = v,
            Self::Launcher(class) => {
                let launcher = world.unit_classes().id_of_handle(class);
                world.units_mut().get_mut(id)?.complex.mLauncherClass = launcher;
            }
            Self::RememberMaxHitPoints => {
                let stats = world.units().get(id)?.unit.mStats?;
                let hp = world.upgrade(stats.raw_u64())?.fields.mMaxHitPoints;
                world.units_mut().get_mut(id)?.complex.mLastHitPoints = hp;
            }
            Self::HealDelayFrom(class) => {
                let delay = world.unit_classes_mut().by_handle_mut(class)?.fields.mHealDelay;
                world.units_mut().get_mut(id)?.complex.mHealSearchTimer = delay;
            }
            Self::LoadoutFrom(class) => {
                let base = world.unit_classes_mut().by_handle_mut(class)?;
                let (ammo, behavior) = (base.fields.mAmmunition, base.links.mBehavior);
                let u = &mut world.units_mut().get_mut(id)?.complex;
                u.mAmmunition = ammo as u32;
                u.mBehavior = behavior;
            }
            Self::RestoreBehavior => {
                let class = world.units().get(id)?.unit.mUnitClass?;
                let behavior = world.class(class)?.links.mBehavior;
                world.units_mut().get_mut(id)?.complex.mBehavior = behavior;
            }
            Self::CopyTransform(src) => {
                let matrix = world.units().get_by_handle(src).map_or([[0.; 4]; 4], |s| s.physical_model.location.m);
                world.units_mut().get_mut(id)?.physical_model.location.m = matrix;
            }
            Self::Transform(matrix) => u.physical_model.location.m = matrix,
            Self::Position(x, y, z) => {
                let m = &mut u.physical_model.location.m;
                m[0][3] = x;
                m[1][3] = y;
                if let Some(z) = z {
                    m[2][3] = z;
                }
            }
            Self::KeepMapPosition => {
                let m = &u.physical_model.location.m;
                c.mLastMapPosition = ee_base::math::types::Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] };
            }
            Self::ModelFrame(frame) => u.physical_model.frame = frame,
            Self::ModelScale(scale) => u.physical_model.scale = scale,
            Self::Color(color) if c.mColor != color => c.mColor = color,
            Self::Color(_) => {}
            Self::Collidable(v) => c.mIsCollidable = i32::from(v),
            Self::Hideable(v) => c.mCanBeHidden = v,
            Self::Planet(id) => c.mPlanetID = id,
            Self::Command(action) => c.mCommand = action,
            Self::FireEffect(handle) => c.mFireEffect.mValue = handle,
            Self::ProductionTime(time) => c.mProductionTime = time,
            Self::RottingTime(time) => c.mRottingAwayTime = time,
            Self::RegenerationTimer(time) => c.mRegenerationTimer = time,
            Self::PhysicsAction(action) => c.mCurrentPhysicsAction = action,
            Self::DisableCommands => c.mIsCommandable = false,
            Self::AnimationPaused(paused) => c.mIsAnimationPaused = paused,
            Self::AnimationTime(time) => c.mAnimationTime = time,
            Self::NextFrame(frame) => c.mNextFrame = frame,
            Self::AnimationFrame { next, fraction } => {
                if c.mAnimationFraction != fraction {
                    c.mAnimationFraction = fraction;
                }
                c.mNextFrame = next;
            }
            Self::TrailTimer(time) => c.mTrailEffectTimer = time,
            Self::RememberHitPoints => c.mLastHitPoints = u.unit.mHitPoints,
            Self::OwnLauncher => c.mLauncherClass = u.unit.mUnitClass,
            // Preserve the sign of zero when the previous and new heights compare equal.
            Self::Height(height) if c.mHeight != height => c.mHeight = height,
            Self::Height(_) => {}
            Self::GateDirection(direction) => c.mGateDirection = direction,
            Self::GateAppearance { tinted, direction } => {
                c.mIsTinted = tinted;
                c.mGateDirection = direction;
            }
            Self::ExitingUnit(id) => c.mExitingUnitID = id,
            Self::Facing(facing) => c.mFacing = facing,
            Self::Tinted(tinted) => c.mIsTinted = tinted,
            Self::Power(power) => c.mPower = power,
        }
        if matches!(self, Self::Transform(_) | Self::CopyTransform(_) | Self::Position(..)) {
            let target = world.units().get(id)?;
            if target.rts.mInUnitStore {
                let m = &target.physical_model.location.m;
                let saved = target.rts.mUnitID;
                let bits = [m[0][3], m[1][3], m[2][3]].map(f32::to_bits);
                world.unit_store.set_location(saved, handle, bits);
            }
        }
        Some(())
    }
}

pub(crate) enum EditTarget {
    Direct(u64),
    ComplexOf(u64),
}

impl From<u64> for EditTarget {
    fn from(unit: u64) -> Self {
        Self::Direct(unit)
    }
}

impl EditTarget {
    fn resolve(self, world: &crate::World) -> Option<u64> {
        match self {
            Self::Direct(unit) => Some(unit),
            Self::ComplexOf(unit) => {
                let complex = world.units().get_by_handle(unit)?.unit.mComplexUnit?;
                world.units().handle_of(complex)
            }
        }
    }
}

/// Resolve links and edit the target under the same World borrow.
pub(crate) fn apply_unit_edit(unit: impl Into<EditTarget>, edit: UnitEdit) -> Option<()> {
    let target = unit.into();
    if matches!(target, EditTarget::Direct(0) | EditTarget::ComplexOf(0)) {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|world| edit.apply_in(world, target.resolve(world)?))
}

/// The C++ statements of the bodies.
pub trait UcHost {
    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        apply_unit_edit(unit, edit);
    }

    /// Replace only this child, even if a broken link makes it look like the head.
    fn replace_gate_child(&mut self, request: crate::units::uu_body::Replacement) -> u64 {
        self.uc(
            crate::units::ucb_gate::EE_UNITS_UCB_REPLACE_UNIT,
            0,
            0,
            request.unit,
            request.player,
            request.class as i64,
            &mut [0.0; 4],
        ) as u64
    }

    /// Owned unit list for building and gate queries.
    fn snapshot_units(&mut self, _tile: u64) -> Vec<u64> {
        Vec::new()
    }

    /// Record a formula while inputs and outputs are borrowed from the caller.
    fn capture_formula(&mut self, record: crate::combat::captured::UnitCapture<'_>) {
        record.commit();
    }

    /// one statement (`EE_UNITS_UC_*`) of class `class`'s body on unit `unit`
    #[allow(clippy::too_many_arguments)]
    fn uc(&mut self, op: i32, class: u64, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64;

    /// Typed statement carrying a Rust struct or matrix directly (default forwards to `uc` for test mocks).
    fn uc_typed(&mut self, op: UcTypedOp<'_>) -> i64 {
        match op {
            UcTypedOp::CombatTimers { class, unit } => {
                for op in [EE_UNITS_UC_UPDATE_RELOAD_TIMER, EE_UNITS_UC_UPDATE_TARGET_SEARCH_TIMER] {
                    self.uc(op, class, unit, 0, 0, 0, &mut [0.0; 4]);
                }
                0
            }
            // Hosts without arena access supply individual fields instead.
            UcTypedOp::TickStart { .. } | UcTypedOp::AnimationInput { .. } => 0,
            UcTypedOp::SetPhysical { class, unit, target, .. } => self.uc(
                crate::units::uc_create::EE_UNITS_UC_SET_PHYSICAL_LOCATION,
                class,
                unit,
                target,
                0,
                0,
                &mut [0.; 4],
            ),
            UcTypedOp::Ripple { class, unit, .. } => {
                self.uc(crate::units::uc_anim::EE_UNITS_UC_RIPPLE_EFFECT_AT, class, unit, 0, 0, 0, &mut [0.; 4])
            }
            UcTypedOp::Ballistic { class, unit, pitch, .. } => {
                let mut f = [0.; 4];
                let result =
                    self.uc(crate::units::ucs_shots::EE_UNITS_UCS_BALLISTIC_PITCH, class, unit, 0, 0, 0, &mut f);
                *pitch = f[0];
                result
            }
            UcTypedOp::Elevation { class, unit, out, .. } => {
                let mut f = [0.; 4];
                self.uc(crate::units::uc_rest::EE_UNITS_UC_R_ELEVATION, class, unit, 0, 0, 0, &mut f);
                *out = f[0];
                0
            }
            UcTypedOp::AirSound { class, unit, sound, .. } => self.uc(
                crate::units::uck_dispatch::EE_UNITS_UCK_D_AIR_SOUND,
                class,
                0,
                unit,
                sound as i64,
                0,
                &mut [0.; 4],
            ),
            UcTypedOp::AnimalId { class, record, out } => {
                let animal =
                    self.uc(crate::units::uc_class::EE_UNITS_UC_FIND_ANIMAL, class, record, 0, 0, 0, &mut [0.; 4]);
                *out = (animal != 0).then(|| {
                    self.uc(
                        crate::units::uc_class::EE_UNITS_UC_ANIMAL_ID,
                        class,
                        record,
                        animal as u64,
                        0,
                        0,
                        &mut [0.; 4],
                    ) as i32
                });
                0
            }
            UcTypedOp::TurretTransform { class, unit, index, .. } => self.uc(
                crate::units::uc_anim::EE_UNITS_UC_TURRET_PART_TRANSFORM,
                class,
                unit,
                0,
                index as i64,
                0,
                &mut [0.0; 4],
            ),
            UcTypedOp::WorldLine { class, unit, .. } => {
                self.uc(crate::units::ucg_sea::EE_UNITS_UCG_WORLD_LINE, class, unit, 0, 0, 0, &mut [0.0; 4])
            }
            UcTypedOp::ScaleTags { class, unit, list, from_stats, .. } => {
                let op = if from_stats {
                    crate::units::ucb_release::EE_UNITS_UCB_TAGS_SCALE_STATS
                } else {
                    crate::units::uc_anim::EE_UNITS_UC_TAGS_SCALE
                };
                self.uc(op, class, unit, list, 0, 0, &mut [0.0; 4])
            }
            UcTypedOp::ProjectedTag { class, unit, list, index, cargo, out, .. } => {
                let (op, arg) = match cargo {
                    Some(cargo) => (crate::units::ucb_release::EE_UNITS_UCB_TAG0_POINT, cargo as i64),
                    None => (crate::units::uc_anim::EE_UNITS_UC_TAG_POINT_AT, index as i64),
                };
                let mut coords = [out[0], out[1], out[2], 0.0];
                let result = self.uc(op, class, unit, list, arg, 0, &mut coords);
                out.copy_from_slice(&coords[..3]);
                result
            }
            UcTypedOp::ClassFill { class, record, .. } => {
                self.uc(crate::units::uc_class::EE_UNITS_UC_CLASS_FILL, class, record, 0, 0, 0, &mut [0.0; 4])
            }
            UcTypedOp::UpdateUnitTile { class, unit, .. } => {
                self.uc(crate::units::uc_create::EE_UNITS_UC_UPDATE_UNIT_TILE, class, unit, 0, 0, 0, &mut [0.0; 4])
            }
            UcTypedOp::LocationMatrix { op, class, unit, target, .. } => {
                let a = if op == crate::units::uca_air::EE_UNITS_UCA_LOCATION_MATRIX { 0 } else { target };
                self.uc(op, class, unit, a, 0, 0, &mut [0.0; 4])
            }
            UcTypedOp::AlignYaw { class, unit, target, .. } => {
                self.uc(crate::units::uc_produce::EE_UNITS_UC_ALIGN_YAW, class, unit, target, 0, 0, &mut [0.0; 4])
            }
            UcTypedOp::BaseCreateAt { class, unit, player_flag, creator, .. } => self.uc(
                crate::units::ucg_sea::EE_UNITS_UCG_BASE_CREATE_AT,
                class,
                unit,
                0,
                player_flag,
                creator as i64,
                &mut [0.0; 4],
            ),
            UcTypedOp::CreateUnitAt { op, class, unit, target_class, player, .. } => {
                self.uc(op, class, unit, target_class, 0, player, &mut [0.0; 4])
            }
            UcTypedOp::TurnGatePart { class, unit, direction, index, .. } => self.uc(
                crate::units::ucb_gate::EE_UNITS_UCB_TURN_GATE_PART,
                class,
                unit,
                0,
                direction,
                index,
                &mut [0.0; 4],
            ),
            UcTypedOp::UnloadById { class, unit, m, cargo_id } => self.uc(
                crate::units::ucb_release::EE_UNITS_UCB_UNLOAD_BY_ID,
                class,
                unit,
                std::ptr::from_ref(m) as usize as u64,
                cargo_id,
                0,
                &mut [0.0; 4],
            ),
        }
    }
}

/// One body's statements on its class and unit.
struct Body<'h, H: UcHost + ?Sized> {
    h: &'h mut H,
    class: u64,
    unit: u64,
}

impl<H: UcHost + ?Sized> Body<'_, H> {
    fn s(&mut self, op: i32) -> i64 {
        self.h.uc(op, self.class, self.unit, 0, 0, 0, &mut [0.0; 4])
    }
    fn sa(&mut self, op: i32, a: u64) -> i64 {
        self.h.uc(op, self.class, self.unit, a, 0, 0, &mut [0.0; 4])
    }
    fn sb(&mut self, op: i32, b: i64) -> i64 {
        self.h.uc(op, self.class, self.unit, 0, b, 0, &mut [0.0; 4])
    }
    fn sab(&mut self, op: i32, a: u64, b: i64) -> i64 {
        self.h.uc(op, self.class, self.unit, a, b, 0, &mut [0.0; 4])
    }
    fn sf(&mut self, op: i32, a: u64, f: &mut [f32; 4]) -> i64 {
        self.h.uc(op, self.class, self.unit, a, 0, 0, f)
    }
}

/// `Heal(unit)`: the healer's path dropped; in range of its heal goal's target, the heal animation and the class's
/// heal effect (between the two or on the target, by the effect's kind), kept as the unit's heal effect.
pub fn heal<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut b = Body { h, class, unit };
    let goal = b.s(EE_UNITS_UC_HEAL_GOAL) as u64;
    b.s(EE_UNITS_UC_DROP_PATH);
    if goal == 0 || b.sa(EE_UNITS_UC_HEAL_IN_RANGE, goal) == 0 {
        return;
    }
    b.sb(EE_UNITS_UC_SET_ANIMATION, 3);
    let effect = b.s(EE_UNITS_UC_HEAL_EFFECT) as u64;
    if effect == 0 {
        return;
    }
    let kind = b.sa(EE_UNITS_UC_EFFECT_KIND, effect) as u32;
    let op = if HEAL_BETWEEN_KINDS.contains(&kind) {
        Some(EE_UNITS_UC_HEAL_BETWEEN)
    } else if HEAL_ON_TARGET_KINDS.contains(&kind) {
        Some(EE_UNITS_UC_HEAL_ON_TARGET)
    } else {
        None
    };
    // the handle the effect manager fills (0 when it makes none)
    b.s(EE_UNITS_UC_RESET_HANDLE);
    if let Some(op) = op {
        if b.sab(op, effect, goal as i64) != 0 {
            return;
        }
    }
    let handle = b.s(EE_UNITS_UC_HANDLE);
    if b.s(EE_UNITS_UC_HEAL_HANDLE) != handle {
        b.sb(EE_UNITS_UC_SET_HEAL_HANDLE, handle);
    }
}

/// `UpdateBuilding(unit)` (EEUCBuilding::Update): production counted down (a finished unit produced, a finished
/// technology researched), the orbitals, camouflage, effects, the rotting parts, the production queue and the
/// garrison's healing.
pub fn update_building<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut b = Body { h, class, unit };
    let production = if let Some(start) = UnitTick::snapshot(b.h, unit) {
        if start.disabled && start.alive {
            return;
        }
        if start.alive {
            start.production
        } else {
            0
        }
    } else {
        if b.s(EE_UNITS_UC_DISABLED) != 0 && b.s(EE_UNITS_UC_HIT_POINTS) > 0 {
            return;
        }
        let time = b.s(EE_UNITS_UC_PRODUCTION_TIME) as i32;
        if time > 0 && b.s(EE_UNITS_UC_HIT_POINTS) > 0 {
            time
        } else {
            0
        }
    };
    if production > 0 && b.s(EE_UNITS_UC_IN_CINEMATIC) == 0 {
        let mut step = b.s(EE_UNITS_UC_TICK_MS) as i32;
        if step == 0 {
            step = 1;
        }
        let mut left = production.wrapping_sub(step);
        if b.s(EE_UNITS_UC_INSTANT_BUILD) != 0 && left >= 0 {
            left = -1;
        }
        if left <= 0 {
            left = 0;
            if b.s(EE_UNITS_UC_RESEARCH_MAKES_UNIT) != 0 {
                let made = b.s(EE_UNITS_UC_RESEARCH_CLASS) as u64;
                if b.sa(EE_UNITS_UC_IS_LAND_BUILDING, made) == 0 && b.sa(EE_UNITS_UC_PRODUCE_UNIT, made) == 0 {
                    left = 5000;
                }
            } else {
                b.s(EE_UNITS_UC_RESEARCH);
                b.s(EE_UNITS_UC_PLAY_NO_EFFECT);
            }
        }
        b.h.edit_unit(b.unit, UnitEdit::ProductionTime(left));
    }
    b.s(EE_UNITS_UC_UPDATE_ORBITALS);
    b.s(EE_UNITS_UC_UPDATE_CAMOUFLAGE_TIMER);
    b.s(EE_UNITS_UC_UPDATE_EFFECTS);
    if b.s(EE_UNITS_UC_COMMAND_KIND) == ACTION_UNIT_ROTTING {
        let time = b.s(EE_UNITS_UC_UPDATE_ROTTING);
        let mut linked = b.sa(EE_UNITS_UC_NEXT_PART, 0) as u64;
        while linked != 0 {
            b.h.edit_unit(linked, UnitEdit::RottingTime(time as i32));
            linked = b.sa(EE_UNITS_UC_NEXT_PART, linked) as u64;
        }
    }
    b.s(EE_UNITS_UC_CONTINUE_PRODUCTION);
    crate::units::uc_anim::heal_garrison(b.h, class, unit);
}

/// `UpdateAnimal(unit)`: physics, effects, timers and animation; fires on attack frames and lets its carcass rot.
pub fn update_animal<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut b = Body { h, class, unit };
    let (frame, start) = UnitTick::remember(b.h, class, unit);
    if b.s(EE_UNITS_UC_HAS_PHYSICS_MODEL) != 0 && start.map_or_else(|| b.s(EE_UNITS_UC_TILE_X) != -10000, |t| t.on_map)
    {
        b.s(EE_UNITS_UC_PHYSICS_STEP);
    }
    b.s(EE_UNITS_UC_UPDATE_EFFECTS);
    b.h.uc_typed(UcTypedOp::CombatTimers { class, unit });
    let result = crate::units::uc_anim::animate(b.h, class, unit);
    refresh_sound(b.h, class, unit);
    match b.s(EE_UNITS_UC_COMMAND_TYPE) {
        ACTION_ATTACK_ENEMY_UNIT | ACTION_ATTACK_LOCATION | ACTION_WAIT_FOR_RELOAD => {
            crate::units::uc_anim::fire_on_attack_frame(b.h, class, unit, result, frame);
        }
        ACTION_RESOURCES_ROTTING => {
            b.s(EE_UNITS_UC_UPDATE_RESOURCES_ROTTING);
        }
        ACTION_UNIT_ROTTING => {
            b.s(EE_UNITS_UC_UPDATE_ROTTING);
        }
        _ => {}
    }
    b.s(EE_UNITS_UC_UPDATE_DONE);
}

/// `RefreshSound(unit)`: the volume, pan and pitch of the unit's animation sound every third tick (off-screen every
/// 21st), when the sound playing is its animation's.
pub fn refresh_sound<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut b = Body { h, class, unit };
    if b.s(EE_UNITS_UC_HAS_SOUND) == 0 || b.s(EE_UNITS_UC_SOUND_NONE) != 0 {
        return;
    }
    let tick = b.s(EE_UNITS_UC_TICKS_DONE) as u32;
    let id = b.s(EE_UNITS_UC_UNIT_ID) as u32;
    if id % 3 != tick % 3 {
        return;
    }
    if id % 0x15 != tick % 0x15 && b.s(EE_UNITS_UC_IN_VIEW) == 0 {
        return;
    }
    let sample = b.s(EE_UNITS_UC_SOUND_SAMPLE) as u32;
    let mut sound = b.s(EE_UNITS_UC_MODEL_SOUND1) as u64;
    if sound == 0 || sample != b.sa(EE_UNITS_UC_SAMPLE_ID, sound) as u32 {
        sound = b.s(EE_UNITS_UC_MODEL_SOUND2) as u64;
        if sound == 0 || sample != b.sa(EE_UNITS_UC_SAMPLE_ID, sound) as u32 {
            sound = 0;
        }
    }
    if sound == 0 {
        return;
    }
    let mut f = [0.0; 4];
    b.sf(EE_UNITS_UC_SOUND_PARAMETERS, sound, &mut f);
    b.sf(EE_UNITS_UC_SET_SOUND_PARAMETERS, 0, &mut f);
}

/// `CreateDeathUnit(unit)`: the class's death unit spawned on the unit's (or its container's) tile, launched at
/// that point (a ground attack from there, owned by the dying unit), with the muzzle flash.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // the original's `!(z > 0)`: a NaN height is raised too
pub fn create_death_unit<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut b = Body { h, class, unit };
    let spawn = b.s(EE_UNITS_UC_DEATH_SPAWN_CLASS) as u64;
    if spawn == 0 {
        return;
    }
    let container = b.s(EE_UNITS_UC_CONTAINER) as u64;
    let at = if container == 0 { unit } else { container };
    let mut point = [0.0; 4];
    b.sf(EE_UNITS_UC_LOCATION, at, &mut point);
    let (x, y) = (b.sa(EE_UNITS_UC_UNIT_TILE_X, at), b.sa(EE_UNITS_UC_UNIT_TILE_Y, at));
    if !(point[2] > 0.0) {
        point[2] = 0.3;
    }
    let created = b.h.uc(EE_UNITS_UC_CREATE_UNIT, class, unit, spawn, x, y, &mut [0.0; 4]) as u64;
    let goal = b.sf(EE_UNITS_UC_NEW_ATTACK_GROUND, 0, &mut point.clone());
    b.sa(EE_UNITS_UC_STOP, created);
    b.h.edit_unit(created, UnitEdit::OwnLauncher);
    b.sa(EE_UNITS_UC_SET_OWNER, created);
    b.sf(EE_UNITS_UC_SET_PROJECTILE_START, created, &mut point.clone());
    b.sab(EE_UNITS_UC_SET_GOAL, created, goal);
    b.sab(EE_UNITS_UC_START_ACTION, created, ACTION_ADVANCE);
    b.sa(EE_UNITS_UC_ACTION_CHANGED, created);
    let flash = b.sa(EE_UNITS_UC_MUZZLE_FLASH, created) as u64;
    if flash != 0 {
        b.sf(EE_UNITS_UC_PLACED_EFFECT, flash, &mut point.clone());
    }
}

/// Runs body `what` of class `class` on unit `unit`.
pub fn run<H: UcHost + ?Sized>(h: &mut H, what: i32, class: u64, unit: u64) {
    match what {
        EE_UNITS_UC_DO_HEAL => heal(h, class, unit),
        EE_UNITS_UC_DO_UPDATE_BUILDING => update_building(h, class, unit),
        EE_UNITS_UC_DO_UPDATE_ANIMAL => update_animal(h, class, unit),
        EE_UNITS_UC_DO_REFRESH_SOUND => refresh_sound(h, class, unit),
        EE_UNITS_UC_DO_CREATE_DEATH_UNIT => create_death_unit(h, class, unit),
        _ => {}
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use std::os::raw::c_void;

    /// Safe handle-based class host statement for Rust callers.
    pub(crate) fn uc_host(stmt: i32, objs: [u64; 3], args: [i64; 2], f: &mut [f32; 4]) -> i64 {
        let [class, unit, a] = objs;
        let [b, c] = args;
        match crate::units::uc_host_fwd::uc(stmt, class, unit, a, b, c, f) {
            Some(v) => v,
            None => (crate::host::game().ee_units_uc_host)(stmt, class, unit, a, b, c, Some(f)),
        }
    }

    /// The game's host (`uc_host`).
    #[derive(Default)]
    pub(crate) struct Game {
        pub(crate) scratch: crate::units::uc_scratch_view::Scratch,
    }

    impl UcHost for Game {
        #[allow(clippy::too_many_arguments)]
        fn uc(&mut self, op: i32, class: u64, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
            if let Some(v) = crate::units::tech_cases::uc(op, unit, a) {
                return v;
            }
            if let Some(v) = crate::units::uc_view::uc_view(
                &mut self.scratch,
                crate::units::uc_view::Kind::Class,
                op,
                class,
                unit,
                a,
                b,
                c,
                f,
            ) {
                return v;
            }
            uc_host(op, [class, unit, a], [b, c], f)
        }
        fn uc_typed(&mut self, op: UcTypedOp<'_>) -> i64 {
            crate::units::uc_scratch_view::run_typed(&mut self.scratch, op)
        }
    }

    /// `EEUnitClass`'s body `what` (`EE_UNITS_UC_DO_*`) of `class` on `unit`.
    pub fn ee_units_uc_body(what: i32, class: *mut c_void, unit: *mut c_void) {
        run(&mut Game::default(), what, class as usize as u64, unit as usize as u64)
    }
}

#[cfg(test)]
#[path = "uc_body_tests.rs"]
mod tests;
