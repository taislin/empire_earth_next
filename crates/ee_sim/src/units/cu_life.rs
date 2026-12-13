//! `EEComplexUnit`'s life-cycle bodies over its C++ members (the units' lane, round 7; were EEComplexUnit.cpp):
//! `CopyFrom`, `ResetEEComplexUnit`, `Init`, `FreeNode`, `SwapGraphic`, `ClearGoals`, `StepAside`, `IsNextToTile`,
//! `UpdateFanaticismColor`, `GetChecksum`. The host operations keep the original callback order.
//! Consecutive record writes share a borrow between callbacks. The choices, loops and arithmetic
//! are here. `unit` is the `EEComplexUnit*`, `a` an object,
//! `b`, `c` values, `f` floats in and out.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_body::*;
use crate::units::cu_cargo::*;
use crate::units::cu_misc::*;
use crate::units::unit_bulk::{EeUnitsComplexCopyIn, EeUnitsComplexResetIn};
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsOrbital, EeUnitsWheel};

// ---- the statements (`op`; `a` the other unit unless noted)
/// `SetAnimationFrame(a->mPhysicalModel.GetFrame())`
pub const EE_UNITS_CU_COPY_ANIMATION_FRAME: i32 = 501;
/// `SetAnimation(a->mAnimation, -1, 0)`
pub const EE_UNITS_CU_COPY_ANIMATION: i32 = 502;
/// `a->GetUnitClass()->mTileSize == GetUnitClass()->mTileSize`
pub const EE_UNITS_CU_SAME_TILE_SIZE: i32 = 503;
/// `mPhysicalModel.SetLocation(a->mPhysicalModel.GetLocation())`
pub const EE_UNITS_CU_COPY_LOCATION: i32 = 504;
/// `GetPlayer()->IsHuman()`
pub const EE_UNITS_CU_PLAYER_IS_HUMAN: i32 = 511;
/// `mBehavior == EEUnitBehavior::sTable[b]`
pub const EE_UNITS_CU_BEHAVIOR_IS: i32 = 512;
/// `mBehavior = (EEUnitBehavior*)a`
pub const EE_UNITS_CU_SET_BEHAVIOR: i32 = 513;
/// `mBehavior`
pub const EE_UNITS_CU_BEHAVIOR: i32 = 514;
/// `GetUnitClass()->mBehavior`
pub const EE_UNITS_CU_CLASS_BEHAVIOR: i32 = 515;
/// `EEUnitBehavior::sTable[b]`
pub const EE_UNITS_CU_BEHAVIOR_TABLE: i32 = 516;
/// `a->mOwner`
pub const EE_UNITS_CU_OTHER_OWNER: i32 = 518;
/// `SetOwner(a)`
pub const EE_UNITS_CU_SET_OWNER: i32 = 519;
/// `GetUnitClass()->GetUnitType() == a->GetUnitClass()->GetUnitType()`
pub const EE_UNITS_CU_SAME_UNIT_TYPE: i32 = 520;
/// unit `a`'s `GetModel()->GetNumParts()`
pub const EE_UNITS_CU_UNIT_MODEL_PARTS: i32 = 521;
/// `SetSound(a->mSound)`
pub const EE_UNITS_CU_COPY_SOUND: i32 = 527;
/// unit `a`'s `GetPlayer()->GetUpgrade(GetUnitClass()->GetUnitType())`
pub const EE_UNITS_CU_UNIT_UPGRADE: i32 = 528;
/// `gCivPowersManager.HasPower(GetPlayer(), kCivPowerCamouflage)`
pub const EE_UNITS_CU_HAS_CAMOUFLAGE_POWER: i32 = 533;
/// `gUnitSetManager.GetSet(gCivPowersManager.GetPowerRecord(kCivPowerCamouflage)->mUnitSet)`
pub const EE_UNITS_CU_CAMOUFLAGE_POWER_SET: i32 = 534;
/// set `a`'s `Contains(unit b's GetUnitClass()->GetUnitType())`
pub const EE_UNITS_CU_SET_CONTAINS_UNIT: i32 = 535;
/// `UpdateCamouflage(mCommand != NULL ? mCommand->mType : 0)`
pub const EE_UNITS_CU_UPDATE_CAMOUFLAGE_COMMAND: i32 = 537;
/// `EEMovePassengers(this, a, a->GetPlayer() != GetPlayer())`
pub const EE_UNITS_CU_MOVE_PASSENGERS: i32 = 541;
/// `EETakeOverLoad(this, a)`
pub const EE_UNITS_CU_TAKE_OVER_LOAD: i32 = 542;
/// unit `a`'s `mGoalQueues.size()`
pub const EE_UNITS_CU_UNIT_GOAL_QUEUE_COUNT: i32 = 543;
/// unit `a`'s `mGoalQueues[b].mGoals.size()`
pub const EE_UNITS_CU_UNIT_GOAL_COUNT: i32 = 544;
/// unit `a`'s `mGoalQueues[b].mGoals[c]`
pub const EE_UNITS_CU_UNIT_GOAL_AT: i32 = 545;
/// goal `a`'s `mKind`
pub const EE_UNITS_CU_GOAL_KIND_OF: i32 = 546;
/// `a->GetPlayer() == GetPlayer()`
pub const EE_UNITS_CU_SAME_PLAYER: i32 = 547;
/// `EEUnloadGoalCast(goal a)->SetUnloadTransport(this)`
pub const EE_UNITS_CU_SET_UNLOAD_TRANSPORT: i32 = 548;
/// goal `a`'s `Clone()`
pub const EE_UNITS_CU_GOAL_CLONE: i32 = 549;
/// `mGoalQueues[b].mGoals.push_back(goal a)`
pub const EE_UNITS_CU_QUEUE_PUSH_GOAL: i32 = 550;
/// goal `a`'s `SetOwner(mGoalQueues[b].GetUnit())`
pub const EE_UNITS_CU_GOAL_SET_QUEUE_OWNER: i32 = 551;
/// `mWaypoints = a->mWaypoints`
pub const EE_UNITS_CU_COPY_WAYPOINTS: i32 = 552;
/// `a->mAreaEffects = a->mAreaEffects` (the original's self-assignment, which clears them)
pub const EE_UNITS_CU_SELF_ASSIGN_AREA_EFFECTS: i32 = 554;
/// `a->mAffectingAreaEffects = a->mAffectingAreaEffects`
pub const EE_UNITS_CU_SELF_ASSIGN_AFFECTING: i32 = 555;
/// unit `a`'s `ReplaceCargo((EEComplexUnit*)b, this)`
pub const EE_UNITS_CU_REPLACE_CARGO_WITH_THIS: i32 = 558;
/// `EEUnit::CopyFrom(a)` (`a` the `RTSUnit*`)
pub const EE_UNITS_CU_UNIT_COPY_FROM: i32 = 559;
// ResetEEComplexUnit's consecutive field writes, separated by host callbacks.
/// `mWaypoints.clear()`
pub const EE_UNITS_CU_RESET_WAYPOINTS: i32 = 564;
/// `mGoalQueues.clear()`
pub const EE_UNITS_CU_RESET_GOAL_QUEUES: i32 = 565;
/// `mPlayer != NULL`
pub const EE_UNITS_CU_HAS_PLAYER: i32 = 571;
/// `mConversionEffect.mValue = -1`
pub const EE_UNITS_CU_RESET_CONVERSION_EFFECT: i32 = 581;
/// `mPhysicalModel.SetModel(NULL)`
pub const EE_UNITS_CU_PM_CLEAR_MODEL: i32 = 583;
/// `mPhysicalModel.SetScale(the float of the bits b)`
pub const EE_UNITS_CU_PM_SET_SCALE: i32 = 584;
/// `mPhysicalModel.SetLocation(GETransformation())`
pub const EE_UNITS_CU_PM_RESET_LOCATION: i32 = 585;
/// `mPhysicalModel.SetFrame(0)`
pub const EE_UNITS_CU_PM_RESET_FRAME: i32 = 586;
/// `mGoalQueues.resize(b, EEUnitVectorItem(this))`
pub const EE_UNITS_CU_RESIZE_GOAL_QUEUES: i32 = 594;
// FreeNode's
/// `EEUnit::FreeNode()`
pub const EE_UNITS_CU_UNIT_FREE_NODE: i32 = 603;
// ClearGoals'
/// `SetGatheredResource(NULL)`
pub const EE_UNITS_CU_CLEAR_GATHERED_RESOURCE: i32 = 604;
/// `mGoalQueues[b].mGoals.size()`
pub const EE_UNITS_CU_QUEUE_GOAL_COUNT: i32 = 605;
/// `mGoalQueues[b].GetFront()->Abandon(this)`
pub const EE_UNITS_CU_QUEUE_ABANDON_FRONT: i32 = 606;
/// `mGoalQueues[b].PopFront()`
pub const EE_UNITS_CU_QUEUE_POP_FRONT_GOAL: i32 = 607;
/// `mGoalQueues[b].GetFront()`
pub const EE_UNITS_CU_QUEUE_FRONT_GOAL: i32 = 608;
/// goal `a`'s `Suits(this)`
pub const EE_UNITS_CU_GOAL_SUITS: i32 = 609;
/// goal `a`'s `Start(this)`
pub const EE_UNITS_CU_GOAL_START: i32 = 610;
// SwapGraphic's (`a` the old graphic, `b` the new one's handle where noted)
/// graphic `a`'s `mStartFrames[b]`
pub const EE_UNITS_CU_GRAPHIC_START_FRAME: i32 = 611;
/// graphic `a`'s `mFrameCounts[b]`
pub const EE_UNITS_CU_GRAPHIC_FRAME_COUNT: i32 = 612;
/// graphic `a`'s `mLastFrames[b]`
pub const EE_UNITS_CU_GRAPHIC_LAST_FRAME: i32 = 613;
/// `UMFloatToLong(the float of the bits b)`
pub const EE_UNITS_CU_FLOAT_TO_LONG: i32 = 614;
/// `SetAnimationFrame(b)`
pub const EE_UNITS_CU_SET_ANIMATION_FRAME: i32 = 615;
/// graphic `a`'s `GetNumParts()`
pub const EE_UNITS_CU_GRAPHIC_NUM_PARTS: i32 = 616;
/// graphic `a`'s `GetOrbitalCount()`
pub const EE_UNITS_CU_GRAPHIC_ORBITAL_COUNT: i32 = 620;
/// graphic `a`'s `GetWheelCount()`
pub const EE_UNITS_CU_GRAPHIC_WHEEL_COUNT: i32 = 627;
// StepAside's
/// `GetUnitClass()->mFamily`
pub const EE_UNITS_CU_CLASS_FAMILY: i32 = 634;
/// `GetStats()->mAttack` (its bits)
pub const EE_UNITS_CU_STATS_ATTACK: i32 = 635;
/// `GetStats()->mMaxVelocity` (its bits)
pub const EE_UNITS_CU_STATS_MAX_VELOCITY: i32 = 636;
/// `a == mPlayer || mPlayer->mEnemies[player a's mPlayerID] == 0`
pub const EE_UNITS_CU_PLAYER_IS_FRIEND: i32 = 637;
/// `EEGatherGoalCast(GetGoal())` (0: none)
pub const EE_UNITS_CU_GATHER_GOAL: i32 = 638;
/// gather goal `a`'s `FindGatherSpot(this)`
pub const EE_UNITS_CU_FIND_GATHER_SPOT: i32 = 639;
/// class `a`'s `mTileSize`
pub const EE_UNITS_CU_CLASS_TILE_SIZE_OF: i32 = 640;
/// Marker for shuffling the local tile vector, with length in b.
pub const EE_UNITS_CU_SCRATCH_TILES_SHUFFLE: i32 = 643;
/// `ee_units_uu_can_stand_on(b, c, this)`
pub const EE_UNITS_CU_CAN_STAND_ON: i32 = 648;
/// `EEUGRust::NewLocation(GE2DPoint(f[0], f[1]), false, true, false, 0.0f, false, 0)`
pub const EE_UNITS_CU_NEW_LOCATION_GOAL: i32 = 649;
/// `SetGoal(goal a, b, c)`
pub const EE_UNITS_CU_SET_GOAL: i32 = 650;
// IsNextToTile's
/// `EEGetSquareRing(GetTileX(), GetTileY(), the class's tile size twice, 1)` into the body's tiles at b
/// (replaced; answered in Rust: cu_view.rs)
pub const EE_UNITS_CU_SCRATCH_SQUARE_RING: i32 = 651;
/// `EEGetRingCorners(0, GetTileX(), GetTileY(), the class's tile size twice, 1)` into the body's tiles at b
/// (replaced; answered in Rust: cu_view.rs)
pub const EE_UNITS_CU_SCRATCH_RING_CORNERS: i32 = 652;
/// `GetTileX()`
pub const EE_UNITS_CU_GET_TILE_X: i32 = 656;
// UpdateFanaticismColor's
/// `gPhysics->mGameTime`
pub const EE_UNITS_CU_GAME_TIME: i32 = 657;
/// `mCloaked`
pub const EE_UNITS_CU_CLOAKED: i32 = 658;
/// `mCloaked = 0`
pub const EE_UNITS_CU_CLEAR_CLOAKED_TIME: i32 = 659;
/// the fanaticism effect's (`EEGraphicEffect::Get(kGraphicEffectFanaticismEffect)`) `mIntParam1`
pub const EE_UNITS_CU_FANATICISM_PERIOD: i32 = 660;
/// the fanaticism effect's `mParam<b>` (b 1..6; its bits)
pub const EE_UNITS_CU_FANATICISM_PARAM: i32 = 661;
/// `static_cast<EeDataGraphicEffectFields*>(EEGraphicEffect::Get(kGraphicEffectFanaticismEffect))` (units round 14)
pub const EE_UNITS_CU_FANATICISM_FIELDS: i32 = 14302;
/// `SetColor(GEColor(f[0], f[1], f[2]))` (the function static `sColor`'s copy)
pub const EE_UNITS_CU_SET_COLOR: i32 = 662;
// GetChecksum's
/// `mComplexUnit->mTimesUpdated`
pub const EE_UNITS_CU_TIMES_UPDATED: i32 = 663;
/// `mComplexUnit->mActiveGroup != NULL`
pub const EE_UNITS_CU_HAS_ACTIVE_GROUP: i32 = 664;
/// `mComplexUnit->mCommand ? mComplexUnit->mCommand->mType : 0`
pub const EE_UNITS_CU_COMMAND_OR_ZERO: i32 = 665;
/// `mComplexUnit`'s location's x, y or z (b 0, 1, 2; its bits)
pub const EE_UNITS_CU_CHECKSUM_LOCATION: i32 = 666;
/// `mComplexUnit->mHeight` (its bits)
pub const EE_UNITS_CU_HEIGHT: i32 = 667;
/// goal `mGoalQueues[b].mGoals[c]`'s `GetOutOfSynchChecksum()`
pub const EE_UNITS_CU_GOAL_CHECKSUM: i32 = 668;
/// `mAffectingAreaEffects.mItems.size()`
pub const EE_UNITS_CU_AFFECTING_COUNT: i32 = 669;
/// `mAffectingAreaEffects.mItems[b]->Checksum()`
pub const EE_UNITS_CU_AFFECTING_CHECKSUM: i32 = 670;
/// `mAreaEffects.mItems.size()`
pub const EE_UNITS_CU_AREA_EFFECT_COUNT: i32 = 671;
/// `mAreaEffects.mItems[b]->Checksum()`
pub const EE_UNITS_CU_AREA_EFFECT_CHECKSUM: i32 = 672;
/// `EEUnit::GetChecksum(b)`
pub const EE_UNITS_CU_UNIT_CHECKSUM: i32 = 673;
// Init's
/// `EEUnit::Init(class a, player b)`
pub const EE_UNITS_CU_UNIT_INIT: i32 = 674;
/// `mIsCollidable =` class `a`'s collidable rule (collidable, not air unless it flies over, not a projectile or a
/// waypoint)
pub const EE_UNITS_CU_INIT_COLLIDABLE: i32 = 675;
/// `mCanBeHidden =` class `a`'s hiding rule
pub const EE_UNITS_CU_INIT_CAN_BE_HIDDEN: i32 = 676;
/// `UMFloor(the float of the bits b)`
pub const EE_UNITS_CU_UM_FLOOR: i32 = 677;
/// `MoveTo(b, c, false)`
pub const EE_UNITS_CU_MOVE_TO: i32 = 678;
/// `UpdateWaterState(false)`
pub const EE_UNITS_CU_UPDATE_WATER_STATE_OFF: i32 = 679;
/// `*(GETransformation*)b = *(const GETransformation*)a` (a copy into the body's own; answered in Rust:
/// cu_view.rs)
pub const EE_UNITS_CU_TRANSFORMATION_COPY: i32 = 681;
/// class `a`'s `mScale` (its bits)
pub const EE_UNITS_CU_CLASS_SCALE: i32 = 682;
/// player `a`'s `GetUpgrade(GetUnitClass()->GetUnitType())->mAreaEffectTemplates[b]`
pub const EE_UNITS_CU_UPGRADE_AREA_TEMPLATE: i32 = 687;
/// `gAEManager.CreateAreaEffect(b, this)`
pub const EE_UNITS_CU_CREATE_AREA_EFFECT: i32 = 688;
/// `mAreaEffects.Add(effect a)`
pub const EE_UNITS_CU_AREA_EFFECTS_ADD: i32 = 689;
/// effect `a`'s `Dereference()`
pub const EE_UNITS_CU_EFFECT_DEREFERENCE: i32 = 690;
/// class `a`'s `mCategory`
pub const EE_UNITS_CU_CLASS_CATEGORY_OF: i32 = 691;

/// The four maxima used to scale the replacement unit. Snapshot one
/// upgrade at a time, before invoking the camouflage checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpgradeLimits {
    pub hit_points: i32,
    pub power: i32,
    pub flight_time: i32,
    pub reload_time: i32,
}

/// Each step copies consecutive fields between two callbacks. A callback
/// may replace either unit, so the host resolves both handles afresh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CopyStep {
    ProjectileStart,
    State { same_size: bool },
    Height,
    Angles { turrets: usize },
    Scaled(EeUnitsComplexCopyIn),
    Movement,
    BuildQueue,
    Production,
    Container,
}

impl CopyStep {
    pub fn apply(self, dst: &mut EeUnitsComplexUnitFields, src: &EeUnitsComplexUnitFields) {
        match self {
            Self::ProjectileStart => dst.mProjectileStart = src.mProjectileStart,
            Self::State { same_size } => copy_state(dst, src, same_size),
            Self::Height => dst.mHeight = src.mHeight,
            Self::Angles { turrets } => copy_part_angles(dst, src, turrets),
            Self::Scaled(input) => crate::units::unit_bulk::copy_first(dst, src, &input),
            Self::Movement => {
                dst.mLastMapPosition = src.mLastMapPosition;
                dst.mU0DC = src.mU0DC;
                dst.mCommand = src.mCommand;
                crate::units::unit_bulk::copy_second(dst, src);
            }
            Self::BuildQueue => dst.mBuildQueue.clone_from(&src.mBuildQueue),
            Self::Production => {
                crate::units::unit_bulk::copy_third(dst, src);
                dst.mHomeBase = src.mHomeBase;
            }
            Self::Container => dst.mContainer = src.mContainer,
        }
    }
}

fn copy_state(dst: &mut EeUnitsComplexUnitFields, src: &EeUnitsComplexUnitFields, same_size: bool) {
    if same_size {
        dst.mAngularVelocity = src.mAngularVelocity;
        dst.mOrientation = src.mOrientation;
    }
    dst.mInitialContactLocation = src.mInitialContactLocation;
    dst.mInitialContactHeading = src.mInitialContactHeading;
    dst.mUnitVariables.clone_from(&src.mUnitVariables);
    dst.mBehavior = src.mBehavior;
}

/// Plain writes in the gaps between calls that can re-enter the unit host.
/// Each phase gets one borrow of the record and leaves later phases untouched.
pub(crate) fn reset_collections(cx: &mut EeUnitsComplexUnitFields) {
    cx.mBuildQueue.clear();
    cx.mCitizenBuildQueue.clear();
    cx.mBoundedPathTiles.clear();
    cx.mCargo.clear();
}

pub(crate) fn reset_map_state(cx: &mut EeUnitsComplexUnitFields) {
    cx.mUnitVariables.clear();
    cx.mUnitVariables.resize(3, 0);
    cx.mLastMapPosition = Default::default();
    cx.mU0DC.x = -10000.0;
    cx.mU0DC.y = -10000.0;
}

pub(crate) fn reset_links(cx: &mut EeUnitsComplexUnitFields) {
    cx.mLauncherClass = None;
    cx.mOwner = None;
    cx.mActiveGroup = None;
    cx.mPreviousPart = None;
    cx.mNextPart = None;
    cx.mHomeBase = None;
    cx.mContainer = None;
    cx.mSound = None;
    cx.mCollisionTile.mX = -10000;
    cx.mCollisionTile.mY = -10000;
    cx.mProjectileStart = Default::default();
    cx.mActiveGoal = None;
    cx.mGoalState = None;
    cx.mConversionEffect.mValue = u32::MAX;
    cx.mHealEffect.mValue = u32::MAX;
    cx.mBlockingUnit = None;
    cx.mPatrolGroup = None;
    cx.mTurretAngles.clear();
    cx.mOrbitals.clear();
    cx.mWheels.clear();
    cx.mGatheredResource = None;
    cx.mLastResource = None;
    cx.mCommand = None;
    cx.mLastAttacker = None;
}

pub(crate) fn reset_appearance(cx: &mut EeUnitsComplexUnitFields) {
    cx.mAngularVelocity = Default::default();
    cx.mOrientation = cx.mAngularVelocity;
    cx.mColor = ee_base::math::types::GeColor { red: 1.0, green: 1.0, blue: 1.0 };
    cx.mMine = None;
}

pub(crate) fn reset_after_release(cx: &mut EeUnitsComplexUnitFields) {
    cx.mHerd = None;
    cx.mHolder = None;
    cx.mFireEffect.mValue = 0;
}

// ---- the bodies (`ee_units_cu_body`'s `what`)
pub const EE_UNITS_CU_DO_COPY_FROM: i32 = 60;
pub const EE_UNITS_CU_DO_RESET: i32 = 61;
pub const EE_UNITS_CU_DO_FREE_NODE: i32 = 63;
pub const EE_UNITS_CU_DO_SWAP_GRAPHIC: i32 = 64;
pub const EE_UNITS_CU_DO_CLEAR_GOALS: i32 = 65;
pub const EE_UNITS_CU_DO_IS_NEXT_TO_TILE: i32 = 67;
pub const EE_UNITS_CU_DO_UPDATE_FANATICISM_COLOR: i32 = 68;
pub const EE_UNITS_CU_DO_GET_CHECKSUM: i32 = 69;

/// `kGoalUnloadTransport`
const GOAL_UNLOAD_TRANSPORT: i64 = 8;
/// the behaviour table's harass, cautious and default entries
const BEHAVIOR_HARASS: i64 = 3;
const BEHAVIOR_CAUTIOUS: i64 = 4;
const BEHAVIOR_DEFAULT: i64 = 5;
/// `kActionIdle`, `kActionWaitForOpenPosition`, `kActionGatherResource`, `kActionMoveToWaitingArea`,
/// `kActionPrepareToMove`
const ACTION_IDLE: i64 = 5000;
const ACTION_WAIT_FOR_OPEN_POSITION: i64 = 4026;
const ACTION_GATHER_RESOURCE: i64 = 4004;
const ACTION_MOVE_TO_WAITING_AREA: i64 = 4023;
const ACTION_PREPARE_TO_MOVE: i64 = 8000;
/// `kUnitFamilyAnimal`
const FAMILY_ANIMAL: i64 = 0x11;
/// `kUnitCategoryLandCitizen`, `kUnitCategoryNavalCitizen`
const CATEGORY_LAND_CITIZEN: i64 = 6;
const CATEGORY_NAVAL_CITIZEN: i64 = 0x16;
/// a full turn (the reset's heading)
const TWO_PI: f32 = 6.283_185_5;

struct S<'h, H: CuHost + ?Sized> {
    h: &'h mut H,
    unit: u64,
}

impl<H: CuHost + ?Sized> S<'_, H> {
    fn q(&mut self, op: i32) -> i64 {
        self.h.cu(op, self.unit, 0, 0, 0, &mut [0.0; 4])
    }
    fn qa(&mut self, op: i32, a: u64) -> i64 {
        self.h.cu(op, self.unit, a, 0, 0, &mut [0.0; 4])
    }
    fn qb(&mut self, op: i32, b: i64) -> i64 {
        self.h.cu(op, self.unit, 0, b, 0, &mut [0.0; 4])
    }
    fn qab(&mut self, op: i32, a: u64, b: i64) -> i64 {
        self.h.cu(op, self.unit, a, b, 0, &mut [0.0; 4])
    }
    fn qbc(&mut self, op: i32, b: i64, c: i64) -> i64 {
        self.h.cu(op, self.unit, 0, b, c, &mut [0.0; 4])
    }
    fn qabc(&mut self, op: i32, a: u64, b: i64, c: i64) -> i64 {
        self.h.cu(op, self.unit, a, b, c, &mut [0.0; 4])
    }
    fn qf(&mut self, op: i32, a: u64, f: &mut [f32; 4]) -> i64 {
        self.h.cu(op, self.unit, a, 0, 0, f)
    }
    fn yes(&mut self, op: i32) -> bool {
        self.q(op) != 0
    }
    fn obj(&mut self, op: i32) -> u64 {
        self.q(op) as u64
    }
    fn float(&mut self, op: i32) -> f32 {
        f32::from_bits(self.q(op) as u32)
    }
}

fn bits(v: f32) -> i64 {
    i64::from(v.to_bits())
}

/// `CopyFrom(other)`: a replaced unit's state into this one (position, timers, the record's scaled copies, goals,
/// cargo, links); `rts` is `other` as the `RTSUnit*` the base class's copy takes.
pub fn copy_from<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64, rts: u64) {
    let s = &mut S { h, unit };
    let pair = [unit, other];
    s.h.copy_step(pair, CopyStep::ProjectileStart);
    s.qa(EE_UNITS_CU_COPY_ANIMATION_FRAME, other);
    s.qa(EE_UNITS_CU_COPY_ANIMATION, other);
    let same_size = s.qa(EE_UNITS_CU_SAME_TILE_SIZE, other) != 0;
    if same_size {
        s.qa(EE_UNITS_CU_COPY_LOCATION, other);
    }
    s.h.copy_step(pair, CopyStep::State { same_size });
    if s.yes(EE_UNITS_CU_PLAYER_IS_HUMAN)
        && (s.qb(EE_UNITS_CU_BEHAVIOR_IS, BEHAVIOR_HARASS) != 0
            || s.qb(EE_UNITS_CU_BEHAVIOR_IS, BEHAVIOR_CAUTIOUS) != 0)
    {
        s.qa(EE_UNITS_CU_SET_BEHAVIOR, 0);
    }
    default_behavior(s);
    s.h.copy_step(pair, CopyStep::Height);
    let owner = s.qa(EE_UNITS_CU_OTHER_OWNER, other) as u64;
    if owner != 0 {
        s.qa(EE_UNITS_CU_SET_OWNER, owner);
    }
    if s.qa(EE_UNITS_CU_SAME_UNIT_TYPE, other) != 0 {
        let src_parts = s.qa(EE_UNITS_CU_UNIT_MODEL_PARTS, other);
        let common_parts =
            if src_parts > 0 { src_parts.min(s.qa(EE_UNITS_CU_UNIT_MODEL_PARTS, unit)).max(0) } else { 0 };
        s.h.copy_step(pair, CopyStep::Angles { turrets: common_parts as usize });
    }
    if s.obj(EE_UNITS_CU_SOUND) != 0 {
        s.q(EE_UNITS_CU_SOUND_STOP);
    }
    s.qa(EE_UNITS_CU_COPY_SOUND, other);
    // the record's copies and the fractions scaled to this unit's maxima (unit_bulk.rs copy_first)
    let stats = s.qa(EE_UNITS_CU_UNIT_UPGRADE, unit) as u64;
    let other_stats = s.qa(EE_UNITS_CU_UNIT_UPGRADE, other) as u64;
    let camouflage = if s.yes(EE_UNITS_CU_HAS_CAMOUFLAGE_POWER) { s.obj(EE_UNITS_CU_CAMOUFLAGE_POWER_SET) } else { 0 };
    let src = s.h.upgrade_limits(other_stats);
    let dst = s.h.upgrade_limits(stats);
    let input = EeUnitsComplexCopyIn {
        other_max_hit_points: src.hit_points,
        max_hit_points: dst.hit_points,
        other_power: src.power,
        power: dst.power,
        other_flight_time: src.flight_time,
        flight_time: dst.flight_time,
        other_reload_time: src.reload_time,
        reload_time: dst.reload_time,
        copy_cloakable: camouflage != 0
            && s.qab(EE_UNITS_CU_SET_CONTAINS_UNIT, camouflage, other as i64) != 0
            && s.qab(EE_UNITS_CU_SET_CONTAINS_UNIT, camouflage, unit as i64) != 0,
    };
    s.h.copy_step(pair, CopyStep::Scaled(input));
    s.q(EE_UNITS_CU_UPDATE_CAMOUFLAGE_COMMAND);
    s.h.copy_step(pair, CopyStep::Movement);
    s.qa(EE_UNITS_CU_MOVE_PASSENGERS, other);
    s.qa(EE_UNITS_CU_TAKE_OVER_LOAD, other);
    let mut i = 0;
    while i < s.qa(EE_UNITS_CU_UNIT_GOAL_QUEUE_COUNT, other) && i < s.qa(EE_UNITS_CU_UNIT_GOAL_QUEUE_COUNT, unit) {
        s.qb(EE_UNITS_CU_GOAL_QUEUE_CLEAR, i);
        let mut j = 0;
        while j < s.qab(EE_UNITS_CU_UNIT_GOAL_COUNT, other, i) {
            let mut goal = s.qabc(EE_UNITS_CU_UNIT_GOAL_AT, other, i, j) as u64;
            if s.qa(EE_UNITS_CU_GOAL_KIND_OF, goal) == GOAL_UNLOAD_TRANSPORT
                && s.qa(EE_UNITS_CU_SAME_PLAYER, other) != 0
            {
                s.qa(EE_UNITS_CU_SET_UNLOAD_TRANSPORT, goal);
            }
            goal = s.qa(EE_UNITS_CU_GOAL_CLONE, goal) as u64;
            s.qab(EE_UNITS_CU_QUEUE_PUSH_GOAL, goal, i);
            s.qab(EE_UNITS_CU_GOAL_SET_QUEUE_OWNER, goal, i);
            j += 1;
        }
        i += 1;
    }
    s.qa(EE_UNITS_CU_COPY_WAYPOINTS, other);
    s.h.copy_step(pair, CopyStep::BuildQueue);
    let research = s.qa(EE_UNITS_CU_UNIT_CURRENT_RESEARCH, other);
    s.qb(EE_UNITS_CU_PLAY_EFFECT, research);
    // the original assigns each of the other unit's containers to itself, which clears them
    s.qa(EE_UNITS_CU_SELF_ASSIGN_AREA_EFFECTS, other);
    s.qa(EE_UNITS_CU_SELF_ASSIGN_AFFECTING, other);
    s.h.copy_step(pair, CopyStep::Production);
    let base = s.obj(EE_UNITS_CU_HOME_BASE);
    if base != 0 {
        s.qa(EE_UNITS_CU_REFERENCE, base);
    }
    s.h.copy_step(pair, CopyStep::Container);
    let container = s.obj(EE_UNITS_CU_CONTAINER);
    if container != 0 {
        s.qa(EE_UNITS_CU_REFERENCE, container);
        s.qab(EE_UNITS_CU_REPLACE_CARGO_WITH_THIS, container, other as i64);
    }
    s.q(EE_UNITS_CU_REFRESH_GOALS);
    s.q(EE_UNITS_CU_REFRESH_ACTIVE_GOAL);
    s.qa(EE_UNITS_CU_UNIT_COPY_FROM, rts);
}

/// unit `a`'s `mCurrentResearch`
pub const EE_UNITS_CU_UNIT_CURRENT_RESEARCH: i32 = 692;

/// A unit without a behaviour takes its class's, else the table's default.
fn default_behavior<H: CuHost + ?Sized>(s: &mut S<'_, H>) {
    if s.obj(EE_UNITS_CU_BEHAVIOR) == 0 {
        if s.yes(EE_UNITS_CU_HAS_CLASS) {
            let b = s.obj(EE_UNITS_CU_CLASS_BEHAVIOR);
            s.qa(EE_UNITS_CU_SET_BEHAVIOR, b);
        }
        if s.obj(EE_UNITS_CU_BEHAVIOR) == 0 {
            let b = s.qb(EE_UNITS_CU_BEHAVIOR_TABLE, BEHAVIOR_DEFAULT) as u64;
            s.qa(EE_UNITS_CU_SET_BEHAVIOR, b);
        }
    }
}

/// `ResetEEComplexUnit(goal_queues, random_heading)`: every mobile-unit field to its default (the record's through
/// unit_bulk.rs, the heading drawn when asked), `goal_queues` empty goal queues.
pub fn reset<H: CuHost + ?Sized>(h: &mut H, unit: u64, goal_queues: i64, random_heading: bool) {
    let s = &mut S { h, unit };
    s.h.update_life(unit, LifeUpdate::ResetCollections);
    for op in [
        EE_UNITS_CU_RESET_WAYPOINTS,
        EE_UNITS_CU_RESET_GOAL_QUEUES,
        EE_UNITS_CU_AREA_EFFECTS_CLEAR,
        EE_UNITS_CU_AREA_EFFECTS_ITEMS_CLEAR,
        EE_UNITS_CU_AFFECTING_CLEAR,
        EE_UNITS_CU_AFFECTING_ITEMS_CLEAR,
    ] {
        s.q(op);
    }
    s.h.update_life(unit, LifeUpdate::ResetMapState);
    // the record's members, from the class and stats as the original read them (the heading's draw first)
    let has_class = s.yes(EE_UNITS_CU_HAS_CLASS);
    let has_stats = has_class && s.yes(EE_UNITS_CU_HAS_PLAYER);
    let heading = if random_heading { s.float(EE_UNITS_CU_RANDOM) * TWO_PI } else { TWO_PI };
    let mut input = if has_class { s.h.reset_defaults(unit, has_stats) } else { EeUnitsComplexResetIn::default() };
    input.heading = heading;
    input.paid_for = has_class && !s.yes(EE_UNITS_CU_IS_LAND_BUILDING);
    s.h.update_life(unit, LifeUpdate::ResetRecord(input));
    let behavior = if has_class {
        s.obj(EE_UNITS_CU_CLASS_BEHAVIOR)
    } else {
        s.qb(EE_UNITS_CU_BEHAVIOR_TABLE, BEHAVIOR_DEFAULT) as u64
    };
    s.qa(EE_UNITS_CU_SET_BEHAVIOR, behavior);
    s.h.update_life(unit, LifeUpdate::ResetLinks);
    s.q(EE_UNITS_CU_PM_CLEAR_MODEL);
    s.qb(EE_UNITS_CU_PM_SET_SCALE, bits(1.0));
    s.q(EE_UNITS_CU_PM_RESET_LOCATION);
    s.q(EE_UNITS_CU_PM_RESET_FRAME);
    s.h.update_life(unit, LifeUpdate::ResetAppearance);
    s.qb(EE_UNITS_CU_RESIZE_GOAL_QUEUES, goal_queues);
    crate::units::cu_world::release_held_units(s.h, unit);
    s.h.update_life(unit, LifeUpdate::ResetAfterRelease);
}

/// `Init(class, placement, player, goal_queues)`: a new unit from its class (collision, hiding, tile, scale, area
/// effects); `placement` the caller's transformation (read through the host).
pub fn init<H: CuHost + ?Sized>(h: &mut H, unit: u64, class: u64, placement: u64, player: u64, goal_queues: i64) {
    let s = &mut S { h, unit };
    // the original's copy of the placement (units round 14: the body's, was a C++ scratch static)
    let mut t = [[0.0f32; 4]; 4];
    s.qab(EE_UNITS_CU_TRANSFORMATION_COPY, placement, t.as_mut_ptr() as usize as i64);
    let (x, y) = (t[0][3], t[1][3]);
    s.qab(EE_UNITS_CU_UNIT_INIT, class, player as i64);
    reset(s.h, unit, goal_queues, true);
    s.qa(EE_UNITS_CU_INIT_COLLIDABLE, class);
    s.qa(EE_UNITS_CU_INIT_CAN_BE_HIDDEN, class);
    let tx = s.qb(EE_UNITS_CU_UM_FLOOR, bits(x));
    let ty = s.qb(EE_UNITS_CU_UM_FLOOR, bits(y));
    s.qbc(EE_UNITS_CU_MOVE_TO, tx, ty);
    s.q(EE_UNITS_CU_UPDATE_WATER_STATE_OFF);
    if s.q(EE_UNITS_CU_TILE_SIZE) > 1 {
        let offset = s.qa(EE_UNITS_CU_CLASS_TILE_SIZE_OF, class) as f32 * 0.5 - 0.5;
        t[0][3] += offset;
        t[1][3] += offset;
    }
    s.h.pm_set_location(unit, &t);
    let scale = s.qa(EE_UNITS_CU_CLASS_SCALE, class);
    s.qb(EE_UNITS_CU_PM_SET_SCALE, scale);
    let properties = s.h.initial_properties(unit, class);
    s.h.update_life(unit, LifeUpdate::Initialize(properties));
    for i in 0..4 {
        let template = s.qab(EE_UNITS_CU_UPGRADE_AREA_TEMPLATE, player, i);
        if template <= 0 {
            continue;
        }
        let effect = s.qb(EE_UNITS_CU_CREATE_AREA_EFFECT, template) as u64;
        s.qa(EE_UNITS_CU_AREA_EFFECTS_ADD, effect);
        s.qa(EE_UNITS_CU_EFFECT_DEREFERENCE, effect);
    }
}

/// `FreeNode()`: the turret angles, orbitals, wheels and model freed, then the base unit's data.
pub fn free_node<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let s = &mut S { h, unit };
    s.h.update_life(unit, LifeUpdate::FreeParts);
    s.q(EE_UNITS_CU_PM_CLEAR_MODEL);
    s.q(EE_UNITS_CU_UNIT_FREE_NODE);
}

/// `SwapGraphic(old, new)`: the unit on another graphic, keeping its animation progress and turret, orbital and
/// wheel angles.
#[allow(clippy::manual_clamp)] // the original's tests, in its order
pub fn swap_graphic<H: CuHost + ?Sized>(h: &mut H, unit: u64, old: u64, new: u64) {
    let s = &mut S { h, unit };
    let state = s.q(EE_UNITS_CU_ANIMATION);
    let frame = s.q(EE_UNITS_CU_PM_FRAME) as u32;
    let old_start = s.qab(EE_UNITS_CU_GRAPHIC_START_FRAME, old, state) as u32;
    // (float)(unsigned long)(frame - start) / (float)count
    let mut fraction =
        frame.wrapping_sub(old_start) as f32 / s.qab(EE_UNITS_CU_GRAPHIC_FRAME_COUNT, old, state) as u32 as f32;
    if fraction < 0.0 {
        fraction = 0.0;
    } else if fraction > 1.0 {
        fraction = 1.0;
    }
    let count = s.qab(EE_UNITS_CU_GRAPHIC_FRAME_COUNT, new, state) as u32 as f32;
    let start = s.qab(EE_UNITS_CU_GRAPHIC_START_FRAME, new, state) as u32;
    let mut frame = (s.qb(EE_UNITS_CU_FLOAT_TO_LONG, bits(count * fraction)) as u32).wrapping_add(start);
    let last = s.qab(EE_UNITS_CU_GRAPHIC_LAST_FRAME, new, state) as u32;
    if frame > last {
        frame = last;
    }
    s.qb(EE_UNITS_CU_SET_ANIMATION_FRAME, i64::from(frame));
    frame = frame.wrapping_add(1);
    if frame > s.qab(EE_UNITS_CU_GRAPHIC_LAST_FRAME, new, state) as u32 {
        frame = s.qab(EE_UNITS_CU_GRAPHIC_START_FRAME, new, state) as u32;
    }
    s.qb(EE_UNITS_CU_SET_NEXT_FRAME, i64::from(frame));
    // Each media query completes outside the arena borrow. A nested swap owns
    // its own vectors and can observe previously completed groups of parts.
    let count = s.qa(EE_UNITS_CU_GRAPHIC_NUM_PARTS, new) as usize;
    let old_count = if count == 0 { 0 } else { s.qa(EE_UNITS_CU_GRAPHIC_NUM_PARTS, old) as u32 as usize };
    s.h.update_life(unit, LifeUpdate::Turrets { count, old_count });
    let count = s.qa(EE_UNITS_CU_GRAPHIC_ORBITAL_COUNT, new) as usize;
    let orbitals = (0..count).map(|i| s.h.graphic_orbital(new, i)).collect();
    s.h.update_life(unit, LifeUpdate::Orbitals(orbitals));
    let count = s.qa(EE_UNITS_CU_GRAPHIC_WHEEL_COUNT, new) as usize;
    let wheels = (0..count).map(|i| s.h.graphic_wheel(new, i)).collect();
    s.h.update_life(unit, LifeUpdate::Wheels(wheels));
}

/// `ClearGoals(index)`: the queue's goals abandoned from the front until one that suits the unit starts.
pub fn clear_goals<H: CuHost + ?Sized>(h: &mut H, unit: u64, index: i64) {
    let s = &mut S { h, unit };
    s.q(EE_UNITS_CU_CLEAR_GATHERED_RESOURCE);
    // `mGoalQueues.size() <= (unsigned long)inIndex`
    if (s.q(EE_UNITS_CU_GOAL_QUEUE_COUNT) as u64) <= index as i32 as u32 as u64 {
        return;
    }
    loop {
        if s.qb(EE_UNITS_CU_QUEUE_GOAL_COUNT, index) <= 0 {
            break;
        }
        s.qb(EE_UNITS_CU_QUEUE_ABANDON_FRONT, index);
        s.qb(EE_UNITS_CU_QUEUE_POP_FRONT_GOAL, index);
        if (index as i32 as u32) < 1 {
            s.q(EE_UNITS_CU_CLEAR_ACTIVE_GOAL);
        }
        s.q(EE_UNITS_CU_REFRESH_GOALS);
        s.q(EE_UNITS_CU_REFRESH_ACTIVE_GOAL);
        if s.qb(EE_UNITS_CU_QUEUE_GOAL_COUNT, index) <= 0 {
            continue;
        }
        let goal = s.qb(EE_UNITS_CU_QUEUE_FRONT_GOAL, index) as u64;
        if s.qa(EE_UNITS_CU_GOAL_SUITS, goal) != 0 {
            s.qa(EE_UNITS_CU_GOAL_START, goal);
            break;
        }
    }
    s.q(EE_UNITS_CU_REFRESH_GOALS);
    s.q(EE_UNITS_CU_REFRESH_ACTIVE_GOAL);
}

/// `StepAside(player, class, x, y, force)`: an idle or gathering unit sent to a random free tile around a
/// footprint being placed (a waiting gatherer looks for another spot); true if it was sent away.
pub fn step_aside<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    player: u64,
    class: u64,
    x: i64,
    y: i64,
    force: bool,
) -> bool {
    let s = &mut S { h, unit };
    let command = if s.yes(EE_UNITS_CU_HAS_COMMAND) { s.q(EE_UNITS_CU_COMMAND_KIND) } else { 0 };
    let unarmed = s.q(EE_UNITS_CU_CLASS_FAMILY) == FAMILY_ANIMAL && s.float(EE_UNITS_CU_STATS_ATTACK) == 0.0;
    if !((command == ACTION_IDLE || command == ACTION_WAIT_FOR_OPEN_POSITION || command == ACTION_GATHER_RESOURCE)
        && s.float(EE_UNITS_CU_STATS_MAX_VELOCITY) > 0.0
        && player != 0
        && (s.qa(EE_UNITS_CU_PLAYER_IS_FRIEND, player) != 0 || unarmed || force))
    {
        return false;
    }
    if command == ACTION_WAIT_FOR_OPEN_POSITION {
        // (the port: a waiting unit whose goal is no longer a gather - the original dereferenced the null cast)
        let gather = s.obj(EE_UNITS_CU_GATHER_GOAL);
        if gather != 0 && s.qa(EE_UNITS_CU_FIND_GATHER_SPOT, gather) != 0 {
            s.qb(EE_UNITS_CU_START_ACTION, ACTION_MOVE_TO_WAITING_AREA);
            s.q(EE_UNITS_CU_ACTION_CHANGED);
        }
        return false;
    }
    let size = s.qa(EE_UNITS_CU_CLASS_TILE_SIZE_OF, class);
    let (min_x, max_x) = (x - size - 1, x + size + 1);
    let (min_y, max_y) = (y - size - 1, y + size + 1);
    // the original's local tile vector (units round 14: the body's, was a C++ scratch static)
    let mut tiles: Vec<[i32; 2]> = Vec::new();
    for tx in min_x..=max_x {
        if tx != min_x && tx != max_x {
            tiles.push([tx as i32, min_y as i32]);
            tiles.push([tx as i32, max_y as i32]);
        } else {
            for ty in min_y..=max_y {
                tiles.push([tx as i32, ty as i32]);
            }
        }
    }
    s.h.shuffle_tiles(s.unit, &mut tiles);
    let mut found = false;
    let (mut fx, mut fy) = (0i64, 0i64);
    while let Some(tile) = tiles.pop() {
        (fx, fy) = (tile[0] as i64, tile[1] as i64);
        found = s.qbc(EE_UNITS_CU_CAN_STAND_ON, fx, fy) != 0;
        if found {
            break;
        }
    }
    if !found {
        return false;
    }
    let mut f = [fx as i32 as f32 + 0.5, fy as i32 as f32 + 0.5, 0.0, 0.0];
    let goal = s.qf(EE_UNITS_CU_NEW_LOCATION_GOAL, 0, &mut f) as u64;
    s.qabc(EE_UNITS_CU_SET_GOAL, goal, i64::from(command == ACTION_GATHER_RESOURCE), 0);
    s.qb(EE_UNITS_CU_START_ACTION, ACTION_PREPARE_TO_MOVE);
    s.q(EE_UNITS_CU_ACTION_CHANGED);
    true
}

/// `mCommand->mType`
pub const EE_UNITS_CU_COMMAND_KIND: i32 = 693;

/// `IsNextToTile(x, y)`: the unit's tile, or one of the side or corner tiles around its footprint.
pub fn is_next_to_tile<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: i64, y: i64) -> bool {
    let s = &mut S { h, unit };
    let tx = s.q(EE_UNITS_CU_GET_TILE_X);
    let ty = s.q(EE_UNITS_CU_TILE_Y);
    if tx == x && ty == y {
        return true;
    }
    // the original's local point vector (units round 14: the body's, was a C++ scratch static)
    let mut points: Vec<crate::units::uu_tiles::Tile> = Vec::new();
    for corners in [false, true] {
        s.h.scratch_ring(unit, corners, &mut points);
        if points.iter().any(|p| x == i64::from(p[0]) && y == i64::from(p[1])) {
            return true;
        }
    }
    false
}

/// `UpdateFanaticismColor`'s function statics: the effect's two colours, the colour, the time last computed
/// (the original's file static `sU563238`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanaticismColors {
    pub cloaked: [f32; 3],
    pub base: [f32; 3],
    pub color: [f32; 3],
    pub time: u32,
}

impl FanaticismColors {
    /// the originals' first values
    pub const START: Self = Self { cloaked: [0.9, 0.0, 0.0], base: [0.6, 0.5, 0.5], color: [0.5, 0.5, 0.5], time: 0 };
}

/// `UpdateFanaticismColor()`: a fanatic unit's colour pulses between the effect's two colours; it ends when the
/// time runs out.
pub fn update_fanaticism_color<H: CuHost + ?Sized>(h: &mut H, unit: u64, c: &mut FanaticismColors) {
    if let Some(colors) = fanaticism_pulse(h, unit, || *c) {
        *c = colors;
    }
}

/// Inactive and expired cloaks never need the shared palette. Take a copy only
/// after those checks, and only replace it when this tick computed a new color.
/// None of the host calls may run while the palette's World is borrowed.
fn fanaticism_pulse<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    load: impl FnOnce() -> FanaticismColors,
) -> Option<FanaticismColors> {
    let s = &mut S { h, unit };
    if !s.yes(EE_UNITS_CU_IS_CLOAKED) {
        return None;
    }
    let now = s.q(EE_UNITS_CU_GAME_TIME) as u32;
    if now > s.q(EE_UNITS_CU_CLOAKED) as u32 {
        s.q(EE_UNITS_CU_CLEAR_TINT);
        s.q(EE_UNITS_CU_CLEAR_CLOAKED_TIME);
        return None;
    }
    let mut c = load();
    let changed = now != c.time;
    if changed {
        let period = s.q(EE_UNITS_CU_FANATICISM_PERIOD) as i32;
        let mut p = [0.0f32; 6];
        for (k, v) in p.iter_mut().enumerate() {
            *v = f32::from_bits(s.qb(EE_UNITS_CU_FANATICISM_PARAM, k as i64 + 1) as u32);
        }
        c.cloaked = [p[0], p[1], p[2]];
        c.base = [p[3], p[4], p[5]];
        // (mCloaked - mGameTime) % (unsigned long)(period * 2), as a long
        let left = (s.q(EE_UNITS_CU_CLOAKED) as u32).wrapping_sub(s.q(EE_UNITS_CU_GAME_TIME) as u32);
        let mut phase = (left % (period.wrapping_mul(2) as u32)) as i32;
        if phase > period {
            phase = period * 2 - phase;
        }
        c.time = now;
        let fraction = phase as f32 / period as f32;
        let rest = 1.0 - fraction;
        for k in 0..3 {
            c.color[k] = c.base[k] * rest + c.cloaked[k] * fraction;
        }
    }
    let mut f = [c.color[0], c.color[1], c.color[2], 0.0];
    s.qf(EE_UNITS_CU_SET_COLOR, 0, &mut f);
    changed.then_some(c)
}

/// `GetChecksum(flags)`: the unit's out-of-sync checksum of the selected parts (the tile and hit points; the
/// physics, the floats as their bits; the goals; the area effects), plus the base unit's; summed as the `long`s
/// they were.
pub fn get_checksum<H: CuHost + ?Sized>(h: &mut H, unit: u64, flags: u32) -> i64 {
    let s = &mut S { h, unit };
    let mut sum: i32 = 0;
    let add = |sum: &mut i32, v: i64| *sum = sum.wrapping_add(v as i32);
    if flags & 1 != 0 {
        let hp = s.q(EE_UNITS_CU_HIT_POINTS) as i32;
        let ty = s.q(EE_UNITS_CU_TILE_Y) as i32;
        let tx = s.q(EE_UNITS_CU_GET_TILE_X) as i32;
        sum = hp.wrapping_add(ty).wrapping_add(tx);
    }
    if flags & 2 != 0 {
        add(&mut sum, s.q(EE_UNITS_CU_TIMES_UPDATED));
        let x = s.qb(EE_UNITS_CU_CHECKSUM_LOCATION, 0) as u32 as i32;
        let group = s.q(EE_UNITS_CU_HAS_ACTIVE_GROUP) as i32;
        let command = s.q(EE_UNITS_CU_COMMAND_OR_ZERO) as i32;
        sum = sum.wrapping_add(group.wrapping_add(command).wrapping_add(x as i32));
        add(&mut sum, i64::from(s.qb(EE_UNITS_CU_CHECKSUM_LOCATION, 1) as u32 as i32));
        add(&mut sum, i64::from(s.qb(EE_UNITS_CU_CHECKSUM_LOCATION, 2) as u32 as i32));
        add(&mut sum, i64::from(s.q(EE_UNITS_CU_HEIGHT) as u32 as i32));
    }
    if flags & 0x20 != 0 {
        let mut i = 0;
        while i < s.q(EE_UNITS_CU_GOAL_QUEUE_COUNT) {
            let count = s.qb(EE_UNITS_CU_QUEUE_GOAL_COUNT, i);
            for j in 0..count {
                add(&mut sum, s.qbc(EE_UNITS_CU_GOAL_CHECKSUM, i, j));
            }
            i += 1;
        }
    }
    if flags & 8 != 0 {
        let mut k = 0;
        while k < s.q(EE_UNITS_CU_AFFECTING_COUNT) {
            add(&mut sum, s.qb(EE_UNITS_CU_AFFECTING_CHECKSUM, k));
            k += 1;
        }
        let mut k = 0;
        while k < s.q(EE_UNITS_CU_AREA_EFFECT_COUNT) {
            add(&mut sum, s.qb(EE_UNITS_CU_AREA_EFFECT_CHECKSUM, k));
            k += 1;
        }
    }
    (s.qb(EE_UNITS_CU_UNIT_CHECKSUM, i64::from(flags)) as i32).wrapping_add(sum) as i64
}

/// Runs body `what` (`EE_UNITS_CU_DO_*` of this module) on `unit`; None for another module's.
pub fn run<H: CuHost + ?Sized>(h: &mut H, what: i32, unit: u64, a: i64, b: i64, _c: i64) -> Option<i64> {
    Some(match what {
        // a: the other unit as an EEComplexUnit*, b: as the RTSUnit*
        EE_UNITS_CU_DO_COPY_FROM => {
            copy_from(h, unit, a as u64, b as u64);
            0
        }
        // a: the goal queue count, b: the random heading
        EE_UNITS_CU_DO_RESET => {
            reset(h, unit, a, b != 0);
            0
        }
        EE_UNITS_CU_DO_FREE_NODE => {
            free_node(h, unit);
            0
        }
        EE_UNITS_CU_DO_SWAP_GRAPHIC => {
            swap_graphic(h, unit, a as u64, b as u64);
            0
        }
        EE_UNITS_CU_DO_CLEAR_GOALS => {
            clear_goals(h, unit, a);
            0
        }
        EE_UNITS_CU_DO_IS_NEXT_TO_TILE => i64::from(is_next_to_tile(h, unit, a, b)),
        EE_UNITS_CU_DO_UPDATE_FANATICISM_COLOR => {
            if let Some(colors) =
                fanaticism_pulse(h, unit, || crate::world::game_hooks::with_world(|w| w.fanaticism_colors))
            {
                crate::world::game_hooks::with_world_mut(|w| w.fanaticism_colors = colors);
            }
            0
        }
        EE_UNITS_CU_DO_GET_CHECKSUM => get_checksum(h, unit, a as u32),
        _ => return crate::units::cu_world::run(h, what, unit, a, b, _c),
    })
}

/// Class fields sampled after setting the model scale. No callbacks occur
/// between these assignments and the first area-effect lookup.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct InitialProperties {
    pub cargo_room: i32,
    pub collision_radius: f32,
    pub category: u32,
    pub deletable: bool,
}

/// One uninterrupted local edit. No media or host callback is needed while
/// applying a change to the borrowed unit.
#[derive(Clone, Debug, PartialEq)]
pub enum LifeUpdate {
    ResetCollections,
    ResetMapState,
    ResetRecord(EeUnitsComplexResetIn),
    ResetLinks,
    ResetAppearance,
    ResetAfterRelease,
    Initialize(InitialProperties),
    FreeParts,
    Turrets { count: usize, old_count: usize },
    Orbitals(Vec<EeUnitsOrbital>),
    Wheels(Vec<EeUnitsWheel>),
}

impl LifeUpdate {
    pub fn apply(self, cx: &mut EeUnitsComplexUnitFields) {
        match self {
            Self::ResetCollections => reset_collections(cx),
            Self::ResetMapState => reset_map_state(cx),
            Self::ResetRecord(input) => crate::units::unit_bulk::ee_units_complex_reset(cx, &input),
            Self::ResetLinks => reset_links(cx),
            Self::ResetAppearance => reset_appearance(cx),
            Self::ResetAfterRelease => reset_after_release(cx),
            Self::Initialize(props) => {
                cx.mCargoRoom = props.cargo_room;
                cx.mCollisionRadius = props.collision_radius;
                cx.mIsCitizen = matches!(i64::from(props.category), CATEGORY_LAND_CITIZEN | CATEGORY_NAVAL_CITIZEN);
                cx.mIsDeletable = props.deletable;
            }
            Self::FreeParts => {
                cx.mTurretAngles.clear();
                cx.mOrbitals.clear();
                cx.mNumOrbitals = 0;
                cx.mWheels.clear();
                cx.mNumWheels = 0;
            }
            Self::Turrets { count, old_count } => {
                cx.mTurretAngles.truncate(old_count);
                cx.mTurretAngles.resize(count, 0.0);
            }
            Self::Orbitals(mut parts) => {
                for (part, old) in parts.iter_mut().zip(&cx.mOrbitals).take(cx.mNumOrbitals as usize) {
                    part.angle = old.angle;
                }
                cx.mNumOrbitals = parts.len() as u32;
                cx.mOrbitals = parts;
            }
            Self::Wheels(mut parts) => {
                for (part, old) in parts.iter_mut().zip(&cx.mWheels).take(cx.mNumWheels as usize) {
                    part.angle = old.angle;
                }
                cx.mNumWheels = parts.len() as u32;
                cx.mWheels = parts;
            }
        }
    }
}

/// Copy only angles shared by the two models. Keep the destination model's
/// radii, speeds and any additional parts.
fn copy_part_angles(dst: &mut EeUnitsComplexUnitFields, src: &EeUnitsComplexUnitFields, turrets: usize) {
    let n = turrets.min(src.mTurretAngles.len()).min(dst.mTurretAngles.len());
    dst.mTurretAngles[..n].copy_from_slice(&src.mTurretAngles[..n]);
    let n = dst.mNumOrbitals.min(src.mNumOrbitals) as usize;
    for (part, old) in dst.mOrbitals.iter_mut().zip(&src.mOrbitals).take(n) {
        part.angle = old.angle;
    }
    let n = dst.mNumWheels.min(src.mNumWheels) as usize;
    for (part, old) in dst.mWheels.iter_mut().zip(&src.mWheels).take(n) {
        part.angle = old.angle;
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::units::cu_body::game::Game;

    /// `EEComplexUnit::Init(class, placement, player, goal_queues)` on `unit` (more arguments than
    /// `ee_units_cu_body` carries).
    pub fn ee_units_cu_init(unit: u64, args: (u64, u64, u64, u32)) {
        init(&mut Game::default(), unit, args.0, args.1, args.2, i64::from(args.3));
    }

    /// `EEComplexUnit::StepAside(player, class, x, y, force)` on `unit`.
    pub fn ee_units_cu_step_aside(unit: u64, actors: (u64, u64), tile: (i64, i64), force: bool) -> bool {
        step_aside(&mut Game::default(), unit, actors.0, actors.1, tile.0, tile.1, force)
    }
}

#[cfg(test)]
#[path = "cu_life_tests.rs"]
mod tests;
