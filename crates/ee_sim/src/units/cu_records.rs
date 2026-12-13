//! Detached record operations for the complex unit host. Decoding does not
//! touch the world. Only plain record operations may run under the borrow.
use crate::ids::{PatrolGroupId, SoundInstanceHandle};
use crate::units::{
    cu_body::*, cu_cargo::*, cu_dump::*, cu_life::*, cu_misc::*, cu_more::*, cu_small::*, cu_world::*, rec,
    u12a_small::*,
};
use crate::world::unit_fields::EeUnitsProductionEntry;
use crate::world::Player;
use crate::World;

pub(super) struct Statement {
    pub op: i32,
    pub unit: u64,
    pub a: u64,
    pub b: i64,
    pub c: i64,
}

pub(super) enum Access {
    Read(u64, Query),
    Write(u64, Change),
}

fn production_entry(technology: i64, flag: i64) -> EeUnitsProductionEntry {
    EeUnitsProductionEntry { mTechnology: technology as i32, mFlag: i32::from(flag != 0) }
}

impl Statement {
    pub(super) fn decode(self) -> Option<Access> {
        use Access::{Read, Write};
        let Self { op, unit, a, b, c } = self;
        let edit = |handle, field| Write(handle, Change::Field(field));
        Some(match op {
            EE_UNITS_CU_S_SET_SOUND => edit(unit, Field::Sound(SoundInstanceHandle::from_u64(a))),
            EE_UNITS_CU_CLEAR_SOUND => edit(unit, Field::Sound(None)),
            EE_UNITS_CU_SET_PATROL_GROUP_FIELD => edit(unit, Field::PatrolGroup(PatrolGroupId::from_raw(a))),
            EE_UNITS_CU_CLEAR_PATROL_GROUP => edit(unit, Field::PatrolGroup(None)),
            EE_UNITS_CU_TIME_WARP_COLOR => edit(unit, Field::TimeWarp),
            EE_UNITS_CU_S_CLEAR_HEAL_EFFECT => edit(unit, Field::ClearHeal),
            EE_UNITS_CU_RESET_CONVERSION_EFFECT => edit(unit, Field::ClearConversion),
            EE_UNITS_CU_CLEAR_FIRE_EFFECT => edit(unit, Field::ClearFire),
            EE_UNITS_CU_S_SET_INVALID => edit(unit, Field::Invalidate),
            EE_UNITS_CU_CLEAR_GOAL_STATE => edit(unit, Field::ClearGoal),
            EE_UNITS_CU_CLEAR_ACTIVE_GOAL => edit(unit, Field::ClearActiveGoal),
            EE_UNITS_CU_CLEAR_ANIMATION_TIME => edit(unit, Field::ClearAnimationTime),
            EE_UNITS_CU_CLEAR_SHIFT_QUEUED => edit(unit, Field::ClearShiftQueued),
            EE_UNITS_CU_CLEAR_TURRET_ANGLES | EE_UNITS_CUM_TURRETS_NULL | EE_UNITS_CUM_TURRETS_DELETE => {
                edit(unit, Field::ClearTurrets)
            }
            EE_UNITS_CU_CLEAR_ORBITALS => edit(unit, Field::ClearOrbitals),
            EE_UNITS_CU_NEW_ORBITALS => edit(unit, Field::NewOrbitals),
            EE_UNITS_CU_CLEAR_WHEELS => edit(unit, Field::ClearWheels),
            EE_UNITS_CU_NEW_WHEELS => edit(unit, Field::NewWheels),
            EE_UNITS_CU_CLEAR_CLOAKED_TIME => edit(unit, Field::ClearCloakedTime),
            EE_UNITS_CU_CLEAR_CLOAKABLE => edit(unit, Field::ClearCloakable),
            EE_UNITS_CU_CLEAR_CLOAKED => edit(unit, Field::ClearCloaked),
            EE_UNITS_CU_ZERO_NUM_AREA_EFFECTS => edit(unit, Field::ResetEffectCount),
            EE_UNITS_CU_COUNT_AREA_EFFECT => edit(unit, Field::CountEffect),
            EE_UNITS_CU_CLEAR_GARRISON => edit(unit, Field::ClearGarrison),
            EE_UNITS_CU_CLEAR_COLLISION => edit(unit, Field::ClearCollision),
            EE_UNITS_CU_HELD_CLEAR => edit(unit, Field::ClearHeld),
            EE_UNITS_CU_BUILD_TARGETS_CLEAR => edit(unit, Field::ClearBuildTargets),
            EE_UNITS_CU_IGNORED_CLEAR => edit(unit, Field::ClearIgnored),
            EE_UNITS_CU_QUEUE_CLEAR => edit(unit, Field::ClearQueue),
            EE_UNITS_CU_QUEUE_POP_BACK => edit(unit, Field::PopQueue),
            EE_UNITS_CU_SET_CURRENT_RESEARCH => edit(unit, Field::Research(b as i32)),
            EE_UNITS_CU_SET_FOUNDATION => edit(unit, Field::Foundation(b != 0)),
            EE_UNITS_CU_SET_PRODUCTION_TIME | EE_UNITS_CU_SET_PRODUCTION_TIME_FIELD => {
                edit(unit, Field::ProductionTime(b as i32))
            }
            EE_UNITS_CU_SET_ANIMATION_FIELD => edit(unit, Field::Animation(b as u32)),
            EE_UNITS_CU_SET_PAUSED => edit(unit, Field::PauseAnimation(b != 0)),
            EE_UNITS_CU_SET_CARGO_ROOM => edit(unit, Field::CargoRoom(b as i32)),
            EE_UNITS_CU_SET_GARRISON_COUNT => edit(unit, Field::GarrisonCount(b as i32)),
            EE_UNITS_CU_SET_GARRISON_POPULATION => edit(unit, Field::GarrisonPopulation(b as i32)),
            EE_UNITS_CU_SET_WATER_STATE => edit(unit, Field::WaterState(b as i32)),
            EE_UNITS_CU_SET_ORBITAL_COUNT => edit(unit, Field::OrbitalCount(b as u32)),
            EE_UNITS_CU_SET_WHEEL_COUNT => edit(unit, Field::WheelCount(b as u32)),
            EE_UNITS_CU_SET_DISABLED_FIELD => edit(unit, Field::Disabled(b != 0)),
            EE_UNITS_CU_SET_DISABLED_REASON => edit(unit, Field::DisabledReason(b as u32)),
            EE_UNITS_CU_SET_CAMOUFLAGE_TIMER => edit(unit, Field::CamouflageTimer(b as u32)),
            EE_UNITS_CU_SET_U32C => edit(unit, Field::U32C(b as u32)),
            EE_UNITS_CU_SET_GROWTH => edit(unit, Field::Growth(f32::from_bits(b as u32))),
            EE_UNITS_CU_SET_COLLISION_RADIUS => edit(unit, Field::CollisionRadius(f32::from_bits(b as u32))),
            EE_UNITS_CU_SET_RELOAD_TIMER => edit(unit, Field::ReloadTimer(b as i32)),
            EE_UNITS_CU_SET_TINTED => edit(unit, Field::Tinted(b != 0)),
            EE_UNITS_CU_CLEAR_FOUNDATION => edit(unit, Field::Foundation(false)),
            EE_UNITS_CU_CLEAR_TINT => edit(unit, Field::Tinted(false)),
            EE_UNITS_CU_PART_SET_BUILT => edit(a, Field::Built(b != 0)),
            EE_UNITS_CU_PART_PAID => edit(a, Field::Paid),
            EE_UNITS_CUM_TURRETS_NEW => edit(unit, Field::NewTurrets(b as u32 as usize)),
            EE_UNITS_CUM_TURRET_ZERO => edit(unit, Field::ResetTurret(b as u32 as usize)),
            EE_UNITS_CU_WHEEL_ANGLE_ZERO => edit(unit, Field::ResetWheel(b as usize)),
            EE_UNITS_CU_HELD_ERASE => edit(unit, Field::RemoveHeld(b as usize)),
            EE_UNITS_CU_CARGO_ERASE_AT => edit(unit, Field::RemoveCargo(b as usize)),
            EE_UNITS_CU_BUILD_QUEUE_ERASE_AT => edit(unit, Field::RemoveTarget(b as usize)),
            EE_UNITS_CU_QUEUE_ERASE_AT => edit(unit, Field::RemoveProduction(b as usize)),
            EE_UNITS_CU_QUEUE_POP_FRONT => edit(unit, Field::RemoveProduction(0)),
            EE_UNITS_CU_CITIZEN_POP_FRONT => edit(unit, Field::RemoveTarget(0)),
            EE_UNITS_CU_QUEUE_PUSH_FRONT => edit(unit, Field::PrependProduction(production_entry(b, c))),
            EE_UNITS_CU_QUEUE_PUSH_BACK => edit(unit, Field::AppendProduction(production_entry(b, c))),
            EE_UNITS_CU_QUEUE_SET_TECHNOLOGY_AT => edit(unit, Field::QueueTechnology(b as usize, c as i32)),
            EE_UNITS_CU_CONTACT_ADD_HEAD => edit(unit, Field::AddContact(a)),
            EE_UNITS_CU_CONTACTS_REMOVE => edit(unit, Field::RemoveContact(a)),
            EE_UNITS_CU_STOP => Write(unit, Change::Stop),
            EE_UNITS_CU_CLEAR_PREVIOUS_NEXT => Write(unit, Change::PreviousNext(false)),
            EE_UNITS_CU_SET_PREVIOUS_NEXT_THIS => Write(unit, Change::PreviousNext(true)),
            EE_UNITS_CU_PREVIOUS_PART => Read(unit, Query::PreviousPart),
            EE_UNITS_CU_NEXT_PART => Read(unit, Query::NextPart),
            EE_UNITS_CU_LAST_ATTACKER => Read(unit, Query::LastAttacker),
            EE_UNITS_CU_OWNER => Read(unit, Query::Owner),
            EE_UNITS_CU_HOLDER => Read(unit, Query::Holder),
            EE_UNITS_CU_CONTAINER => Read(unit, Query::Container),
            EE_UNITS_CU_HOME_BASE => Read(unit, Query::HomeBase),
            EE_UNITS_CU_MINE => Read(unit, Query::Mine),
            EE_UNITS_CU_GATHERED => Read(unit, Query::Gathered),
            EE_UNITS_CU_BLOCKING_UNIT => Read(unit, Query::Blocking),
            EE_UNITS_CU_LAST_RESOURCE => Read(unit, Query::LastResource),
            EE_UNITS_CU_PART_NEXT => Read(a, Query::NextPart),
            EE_UNITS_CU_UNIT_CONTAINER => Read(a, Query::Container),
            EE_UNITS_CU_UNIT_PREVIOUS_PART => Read(a, Query::PreviousPart),
            EE_UNITS_CU_OTHER_OWNER => Read(a, Query::Owner),
            EE_UNITS_CU_T_SET_OWNER_FIELD => Write(unit, Change::Link(Link::Owner, a)),
            EE_UNITS_CU_SET_GATHERED_FIELD => Write(unit, Change::Link(Link::GatheredResource, a)),
            EE_UNITS_CU_SET_PREVIOUS_PART => Write(unit, Change::Link(Link::PreviousPart, a)),
            EE_UNITS_CU_SET_BLOCKING_FIELD => Write(unit, Change::Link(Link::BlockingUnit, a)),
            EE_UNITS_CU_SET_LAST_RESOURCE_FIELD => Write(unit, Change::Link(Link::LastResource, a)),
            EE_UNITS_CU_SET_HOLDER_FIELD => Write(unit, Change::Link(Link::Holder, a)),
            EE_UNITS_CU_SET_MINE_FIELD => Write(unit, Change::Link(Link::Mine, a)),
            EE_UNITS_CU_SET_HOME_BASE_FIELD => Write(unit, Change::Link(Link::HomeBase, a)),
            EE_UNITS_CU_CLEAR_LAST_ATTACKER => Write(unit, Change::Link(Link::LastAttacker, 0)),
            EE_UNITS_CU_CLEAR_OWNER => Write(unit, Change::Link(Link::Owner, 0)),
            EE_UNITS_CU_CLEAR_HOLDER_FIELD => Write(unit, Change::Link(Link::Holder, 0)),
            EE_UNITS_CU_CLEAR_CONTAINER => Write(unit, Change::Link(Link::Container, 0)),
            EE_UNITS_CU_CLEAR_PREVIOUS_PART => Write(unit, Change::Link(Link::PreviousPart, 0)),
            EE_UNITS_CU_CLEAR_NEXT_PART => Write(unit, Change::Link(Link::NextPart, 0)),
            EE_UNITS_CU_CLEAR_HOME_BASE => Write(unit, Change::Link(Link::HomeBase, 0)),
            EE_UNITS_CU_CLEAR_MINE => Write(unit, Change::Link(Link::Mine, 0)),
            EE_UNITS_CU_UNIT_CLEAR_CONTAINER => Write(a, Change::Link(Link::Container, 0)),
            EE_UNITS_CU_SET_CONTAINER_THIS => Write(a, Change::Link(Link::Container, unit)),
            EE_UNITS_CU_S_HELD_PUSH => Write(unit, Change::Link(Link::AppendHeld, a)),
            EE_UNITS_CU_CARGO_PUSH => Write(unit, Change::Link(Link::AppendCargo, a)),
            EE_UNITS_CU_CARGO_SET_AT => Write(unit, Change::Link(Link::CargoAt(b as usize), a)),
            EE_UNITS_CU_BUILD_QUEUE_PUSH_BACK => Write(unit, Change::Link(Link::AppendTarget, a)),
            EE_UNITS_CU_BUILD_QUEUE_PUSH_FRONT => Write(unit, Change::Link(Link::PrependTarget, a)),
            EE_UNITS_CU_T_WEAPON_TAG => Read(unit, Query::WeaponTag),
            EE_UNITS_CU_S_HAS_SOUND => Read(unit, Query::HasSound),
            EE_UNITS_CU_S_HEAL_EFFECT_NONE => Read(unit, Query::NoHealEffect),
            EE_UNITS_CU_CONVERSION_IS_NONE => Read(unit, Query::NoConversion),
            EE_UNITS_CU_FIRE_EFFECT => Read(unit, Query::FireEffect),
            EE_UNITS_CU_HIT_POINTS | EE_UNITS_CUM_HIT_POINTS => Read(unit, Query::HitPoints),
            EE_UNITS_CU_IS_BUILT | EE_UNITS_CUM_IS_BUILT => Read(unit, Query::Built),
            EE_UNITS_CU_CURRENT_RESEARCH => Read(unit, Query::Research),
            EE_UNITS_CU_SOUND => Read(unit, Query::Sound),
            EE_UNITS_CU_PATROL_GROUP => Read(unit, Query::PatrolGroup),
            EE_UNITS_CU_FOUNDATION_FIELD => Read(unit, Query::Foundation),
            EE_UNITS_CU_HAS_COMMAND => Read(unit, Query::HasCommand),
            EE_UNITS_CU_ANIMATION => Read(unit, Query::Animation),
            EE_UNITS_CU_QUEUE_SIZE | EE_UNITS_CUM_BUILD_QUEUE_SIZE => Read(unit, Query::QueueSize),
            EE_UNITS_CU_QUEUE_EMPTY => Read(unit, Query::QueueEmpty),
            EE_UNITS_CU_QUEUE_FRONT_FLAG => Read(unit, Query::FrontFlag),
            EE_UNITS_CU_QUEUE_BACK_TECHNOLOGY => Read(unit, Query::BackTech),
            EE_UNITS_CU_CARGO_ROOM => Read(unit, Query::CargoRoom),
            EE_UNITS_CU_GARRISON_COUNT => Read(unit, Query::GarrisonCount),
            EE_UNITS_CU_GARRISON_POPULATION => Read(unit, Query::GarrisonPopulation),
            EE_UNITS_CU_CARGO_COUNT | EE_UNITS_CU_CARGO_SIZE | EE_UNITS_CU_NUM_CARGO_UNITS => {
                Read(unit, Query::CargoCount)
            }
            EE_UNITS_CU_TILE_X_FIELD | EE_UNITS_CU_GET_TILE_X => Read(unit, Query::TileX),
            EE_UNITS_CU_TILE_Y => Read(unit, Query::TileY),
            EE_UNITS_CU_COLLISION_STATE => Read(unit, Query::CollisionState),
            EE_UNITS_CU_HAS_GOAL_STATE => Read(unit, Query::HasGoalState),
            EE_UNITS_CU_DISABLED => Read(unit, Query::Disabled),
            EE_UNITS_CU_IS_CLOAKED => Read(unit, Query::HasCloakTime),
            EE_UNITS_CU_CLOAKED => Read(unit, Query::CloakTime),
            EE_UNITS_CU_CLOAKABLE => Read(unit, Query::Cloakable),
            EE_UNITS_CU_CLOAKED_FIELD => Read(unit, Query::Cloaked),
            EE_UNITS_CU_GATHERED_VALID => Read(unit, Query::GatheredValid),
            EE_UNITS_CU_PREVIOUS_NEXT => Read(unit, Query::PreviousNext),
            EE_UNITS_CU_HAS_CLASS => Read(unit, Query::HasClass),
            EE_UNITS_CU_IS_LOCKED => Read(unit, Query::Locked),
            EE_UNITS_CU_IS_COLLIDABLE => Read(unit, Query::Collidable),
            EE_UNITS_CU_GROWTH => Read(unit, Query::Growth),
            EE_UNITS_CU_COLLISION_RADIUS => Read(unit, Query::Radius),
            EE_UNITS_CU_IS_DELETABLE => Read(unit, Query::Deletable),
            EE_UNITS_CU_HELD_COUNT => Read(unit, Query::HeldCount),
            EE_UNITS_CU_BUILD_TARGET_COUNT => Read(unit, Query::TargetCount),
            EE_UNITS_CUM_UNIT_ID => Read(unit, Query::UnitId),
            EE_UNITS_CU_TIMES_UPDATED => Read(unit, Query::TimesUpdated),
            EE_UNITS_CU_HAS_ACTIVE_GROUP => Read(unit, Query::HasActiveGroup),
            EE_UNITS_CU_HEIGHT => Read(unit, Query::Height),
            EE_UNITS_CU_PART_IS_BUILT => Read(a, Query::Built),
            EE_UNITS_CU_OTHER_HIT_POINTS | EE_UNITS_CU_UNIT_HIT_POINTS => Read(a, Query::HitPoints),
            EE_UNITS_CU_UNIT_TILE_X | EE_UNITS_CUM_TILE_X_OF => Read(a, Query::TileX),
            EE_UNITS_CU_UNIT_TILE_Y | EE_UNITS_CUM_TILE_Y_OF => Read(a, Query::TileY),
            EE_UNITS_CU_UNIT_CURRENT_RESEARCH => Read(a, Query::Research),
            EE_UNITS_CU_UNIT_VALID => Read(a, Query::Valid),
            EE_UNITS_CU_OTHER_COLLIDABLE => Read(a, Query::CollisionFlag),
            EE_UNITS_CU_UNIT_PLANET => Read(a, Query::Planet),
            EE_UNITS_CU_QUEUE_TECHNOLOGY_AT => Read(unit, Query::Technology(b as usize)),
            EE_UNITS_CU_CARGO_AT => Read(unit, Query::Cargo(b as u32 as usize)),
            EE_UNITS_CU_CARGO_ID_AT => Read(unit, Query::CargoId(b as u32 as usize)),
            EE_UNITS_CU_CITIZEN_AT => Read(unit, Query::BuildTarget(b as usize)),
            EE_UNITS_CU_HELD_HOLDER_IS_THIS => Read(unit, Query::HeldByUnit(b as usize)),
            EE_UNITS_CU_CITIZEN_FRONT => Read(unit, Query::BuildTarget(0)),
            EE_UNITS_CU_QUEUE_FRONT_TECHNOLOGY => Read(unit, Query::Technology(0)),
            EE_UNITS_CU_DUMP_QUEUE_SIZE => Read(unit, if b == 0 { Query::QueueSize } else { Query::TargetCount }),
            EE_UNITS_CU_DUMP_TILE => Read(unit, if b == 0 { Query::TileX } else { Query::TileY }),
            EE_UNITS_CU_UNIT_TILE => Read(a, if b == 0 { Query::TileX } else { Query::TileY }),
            EE_UNITS_CU_DUMP_COLLISION_TILE => Read(unit, Query::CollisionTile(b == 0)),
            EE_UNITS_CU_CONTACT_MISSING => Read(unit, Query::ContactMissing(a)),
            EE_UNITS_CU_HELD_FIND => Read(unit, Query::FindHeld(a)),
            EE_UNITS_CU_STATS_RANGE => Read(unit, Query::Range),
            EE_UNITS_CU_STATS_SCALE => Read(unit, Query::Scale),
            EE_UNITS_CU_FIRES_OVER_WALLS => Read(unit, Query::FiresOverWalls),
            EE_UNITS_CU_STATS_ATTACK => Read(unit, Query::Attack),
            EE_UNITS_CU_STATS_MAX_VELOCITY => Read(unit, Query::MaxVelocity),
            EE_UNITS_CUM_MAX_HIT_POINTS => Read(unit, Query::MaxHitPoints),
            EE_UNITS_CU_AREA_EFFECT_OF => Read(a, Query::AreaEffect),
            EE_UNITS_CU_VITAL_BUILDINGS => Read(unit, Query::VitalBuildings),
            EE_UNITS_CU_NUM_CAPITOLS => Read(unit, Query::Capitols),
            EE_UNITS_CU_HEROES_IN_PRODUCTION => Read(unit, Query::HeroesInProduction),
            EE_UNITS_CU_HERO_LIMIT => Read(unit, Query::HeroLimit),
            EE_UNITS_CU_JIT_MANUFACTURING => Read(unit, Query::JitManufacturing),
            EE_UNITS_CU_INSTANT_BUILD => Read(unit, Query::InstantBuild),
            EE_UNITS_CU_PLAYER_ID | EE_UNITS_CU_DUMP_PLAYER_ID | EE_UNITS_CUM_PLAYER_ID => Read(unit, Query::PlayerId),
            EE_UNITS_CU_ENEMY_STATE => Read(unit, Query::EnemyState(a)),
            EE_UNITS_CU_HOSTILE => Read(unit, Query::Hostile(a)),
            EE_UNITS_CU_PLAYER_IS_FRIEND => Read(unit, Query::Friend(a)),
            EE_UNITS_CU_SET_HEROES_IN_PRODUCTION => Write(unit, Change::HeroesInProduction(b as i32)),
            EE_UNITS_CU_HAS_COMPUTER_PLAYER => Read(unit, Query::HasComputer),
            EE_UNITS_CU_UNIT_IS_HUMAN => Read(a, Query::IsHuman),
            EE_UNITS_CU_PLAYER_IS_HUMAN => Read(unit, Query::IsHuman),
            EE_UNITS_CU_NUM_TOWNS => Read(unit, Query::TownCount),
            EE_UNITS_CU_TOWN_AT => Read(unit, Query::TownAt(b as u32 as usize)),
            EE_UNITS_CU_SAME_PLAYER => Read(unit, Query::SamePlayer(a)),
            EE_UNITS_CU_SAME_UNIT_TYPE => Read(unit, Query::SameType(a)),
            EE_UNITS_CU_SAME_TILE_SIZE => Read(unit, Query::SameTileSize(a)),
            _ => return None,
        })
    }
}

pub(super) enum Query {
    Stance(u64),
    EnemyState(u64),
    StanceToward(u64),
    Hostile(u64),
    Friend(u64),
    HasComputer,
    HasHuman,
    ComplexDisabled,
    ComplexProtected,
    IsHuman,
    TownCount,
    TownAt(usize),
    SamePlayer(u64),
    SameType(u64),
    SameTileSize(u64),
    VitalBuildings,
    Capitols,
    HeroesInProduction,
    HeroLimit,
    JitManufacturing,
    InstantBuild,
    PlayerId,
    PreviousPart,
    NextPart,
    LastAttacker,
    Owner,
    Holder,
    Container,
    HomeBase,
    Mine,
    Gathered,
    Blocking,
    LastResource,
    WeaponTag,
    HasSound,
    NoHealEffect,
    NoConversion,
    FireEffect,
    HitPoints,
    Built,
    Research,
    Sound,
    PatrolGroup,
    Foundation,
    HasCommand,
    Animation,
    QueueSize,
    QueueEmpty,
    FrontFlag,
    BackTech,
    CargoRoom,
    GarrisonCount,
    GarrisonPopulation,
    CargoCount,
    TileX,
    TileY,
    CollisionState,
    HasGoalState,
    Disabled,
    HasCloakTime,
    CloakTime,
    Cloakable,
    Cloaked,
    GatheredValid,
    PreviousNext,
    HasClass,
    Locked,
    Collidable,
    Growth,
    Radius,
    Deletable,
    HeldCount,
    TargetCount,
    UnitId,
    TimesUpdated,
    HasActiveGroup,
    Height,
    Valid,
    CollisionFlag,
    Planet,
    Technology(usize),
    Cargo(usize),
    CargoId(usize),
    BuildTarget(usize),
    HeldByUnit(usize),
    CollisionTile(bool),
    ContactMissing(u64),
    FindHeld(u64),
    Range,
    Scale,
    FiresOverWalls,
    Attack,
    MaxVelocity,
    MaxHitPoints,
    AreaEffect,
}

// The enemies table is directional and indexed by the target's saved ID.
// Only placed players can participate in this lookup.
fn stance(from: Option<&Player>, to: Option<&Player>) -> i64 {
    match (from, to) {
        (Some(a), Some(b)) => i64::from(a.saved.mEnemies[b.raw_id() as usize]),
        _ => 0,
    }
}

impl Query {
    pub(super) fn get(self, world: &World, handle: u64) -> i64 {
        let player =
            |handle| rec::unit_in(world, handle).and_then(|u| u.rts.mPlayer).map_or(0, |id| world.player_handle(id));
        let units = world.units();
        let Some((id, x)) = rec::unit_id_in(world, handle).and_then(|id| units.get(id).map(|x| (id, x))) else {
            return match self {
                Self::SamePlayer(other) => i64::from(player(other) == 0),
                Self::ContactMissing(_) | Self::Friend(_) => 1,
                Self::FindHeld(_) => -1,
                _ => 0,
            };
        };
        let cx = &x.complex;
        let linked = |other| units.handle_of_opt(other) as i64;
        let complex = || x.unit.mComplexUnit.and_then(|id| units.get(id));
        let stats = || world.upgrade(crate::ids::StatsHandle::opt_u64(x.unit.mStats)).map(|s| &s.fields);
        let owner = || x.rts.mPlayer.and_then(|id| world.player(id));
        let other_owner = |handle| world.player(rec::unit_in(world, handle)?.rts.mPlayer?);
        let explicit = |handle: u64| world.player(world.player_id_of_addr(handle as usize)?);
        // Object/list queries also accept players staged during a load.
        let registered = || owner().or_else(|| world.player_by_handle(world.player_handle(x.rts.mPlayer?)));
        let lists = || registered()?.lists.as_deref();
        let classes = |other| {
            let left = world.class(x.unit.mUnitClass?)?;
            let right = world.class(rec::unit_in(world, other)?.unit.mUnitClass?)?;
            Some((left, right))
        };
        match self {
            Self::Stance(other) => stance(owner(), other_owner(other)),
            Self::StanceToward(handle) => stance(owner(), explicit(handle)),
            Self::EnemyState(handle) => stance(explicit(handle), owner()),
            Self::Hostile(other) => {
                let (mine, theirs) = (owner(), other_owner(other));
                i64::from(mine.zip(theirs).is_some_and(|(a, b)| !std::ptr::eq(a, b)) && stance(mine, theirs) != 0)
            }
            Self::Friend(handle) => {
                let mine = owner();
                i64::from(mine.is_some_and(|p| p.as_handle() == handle) || stance(mine, explicit(handle)) == 0)
            }
            Self::ComplexDisabled => i64::from(complex().is_some_and(|u| u.complex.mIsDisabled)),
            Self::ComplexProtected => i64::from(
                complex().is_some_and(|u| u.complex.mIsDisabled && matches!(u.complex.mDisabledReason, 0x1a | 0x1c)),
            ),
            Self::HasComputer => i64::from(registered().is_some_and(|p| !p.objects.mComputerPlayer.is_null())),
            Self::HasHuman => i64::from(registered().is_some_and(|p| !p.objects.mHumanPlayer.is_null())),
            Self::IsHuman => i64::from(registered().is_some_and(Player::is_human)),
            Self::TownCount => lists().map_or(0, |l| {
                use crate::units::player_lists::*;
                i64::from(ee_units_lists_len(l, EE_UNITS_LISTS_TOWNS) as u32)
            }),
            Self::TownAt(index) => lists().map_or(0, |l| {
                use crate::units::player_lists::*;
                ee_units_lists_at(l, EE_UNITS_LISTS_TOWNS, index) as i64
            }),
            Self::SamePlayer(other) => {
                i64::from(player(other) == x.rts.mPlayer.map_or(0, |id| world.player_handle(id)))
            }
            Self::SameType(other) => {
                i64::from(classes(other).is_some_and(|(a, b)| a.fields.mUnitType == b.fields.mUnitType))
            }
            Self::SameTileSize(other) => {
                i64::from(classes(other).is_some_and(|(a, b)| a.fields.mTileSize == b.fields.mTileSize))
            }
            Self::VitalBuildings => owner().map_or(0, |p| i64::from(p.saved.mNumVitalBuildings)),
            Self::Capitols => owner().map_or(0, |p| i64::from(p.saved.mNumCapitols)),
            Self::HeroesInProduction => owner().map_or(0, |p| i64::from(p.fields.mNumHeroesInProduction)),
            Self::HeroLimit => owner().map_or(0, |p| i64::from(p.fields.mHeroLimit)),
            Self::JitManufacturing => owner().map_or(0, |p| i64::from(p.fields.mJITManufacturing)),
            Self::InstantBuild => owner().map_or(0, |p| i64::from(p.fields.mInstantBuild)),
            Self::PlayerId => owner().map_or(0, |p| i64::from(p.rts.mPlayerID)),
            Self::PreviousPart => linked(cx.mPreviousPart),
            Self::NextPart => linked(cx.mNextPart),
            Self::LastAttacker => linked(cx.mLastAttacker),
            Self::Owner => linked(cx.mOwner),
            Self::Holder => linked(cx.mHolder),
            Self::Container => linked(cx.mContainer),
            Self::HomeBase => linked(cx.mHomeBase),
            Self::Mine => linked(cx.mMine),
            Self::Gathered => linked(cx.mGatheredResource),
            Self::Blocking => linked(cx.mBlockingUnit),
            Self::LastResource => linked(cx.mLastResource),
            Self::WeaponTag => i64::from(cx.mWeaponTagPoint),
            Self::HasSound => i64::from(cx.mSound.is_some()),
            Self::NoHealEffect => i64::from(cx.mHealEffect.mValue == u32::MAX),
            Self::NoConversion => i64::from(cx.mConversionEffect.mValue == u32::MAX),
            Self::FireEffect => i64::from(cx.mFireEffect.mValue),
            Self::HitPoints => i64::from(x.unit.mHitPoints),
            Self::Built => i64::from(cx.mIsBuilt),
            Self::Research => i64::from(cx.mCurrentResearch),
            Self::Sound => SoundInstanceHandle::opt_raw(cx.mSound) as i64,
            Self::PatrolGroup => cx.mPatrolGroup.map_or(0, PatrolGroupId::to_raw) as i64,
            Self::Foundation => i64::from(cx.mIsFoundation),
            Self::HasCommand => i64::from(cx.mCommand.is_some()),
            Self::Animation => i64::from(cx.mAnimation),
            Self::QueueSize => cx.mBuildQueue.len() as i64,
            Self::QueueEmpty => i64::from(cx.mBuildQueue.is_empty()),
            Self::FrontFlag => i64::from(cx.mBuildQueue[0].mFlag),
            Self::BackTech => i64::from(cx.mBuildQueue.last().expect("nonempty production queue").mTechnology),
            Self::CargoRoom => i64::from(cx.mCargoRoom),
            Self::GarrisonCount => i64::from(cx.mGarrisonCount),
            Self::GarrisonPopulation => i64::from(cx.mGarrisonPopulation),
            Self::CargoCount => cx.mCargo.len() as i64,
            Self::TileX => i64::from(x.rts.mTileX),
            Self::TileY => i64::from(x.rts.mTileY),
            Self::CollisionState => i64::from(cx.mCollisionState),
            Self::HasGoalState => i64::from(cx.mGoalState.is_some()),
            Self::Disabled => i64::from(cx.mIsDisabled),
            Self::HasCloakTime => i64::from(cx.mCloaked > 0),
            Self::CloakTime => i64::from(cx.mCloaked),
            Self::Cloakable => i64::from(cx.mIsCloakable),
            Self::Cloaked => i64::from(cx.mIsCloaked),
            Self::GatheredValid => i64::from(
                cx.mGatheredResource.and_then(|id| units.get(id)).is_some_and(|resource| resource.rts.mIsValid),
            ),
            Self::PreviousNext => {
                linked(cx.mPreviousPart.and_then(|id| units.get(id)).and_then(|p| p.complex.mNextPart))
            }
            Self::HasClass => i64::from(x.unit.mUnitClass.is_some()),
            Self::Locked => i64::from(cx.mIsLocked),
            Self::Collidable => i64::from(cx.mIsCollidable != 0),
            Self::Growth => i64::from(cx.mGrowth.to_bits()),
            Self::Radius => i64::from(cx.mCollisionRadius.to_bits()),
            Self::Deletable => i64::from(cx.mIsDeletable),
            Self::HeldCount => cx.mHeldUnits.len() as i64,
            Self::TargetCount => cx.mCitizenBuildQueue.len() as i64,
            Self::UnitId => i64::from(x.rts.mUnitID as i32),
            Self::TimesUpdated => complex().map_or(0, |u| i64::from(u.complex.mTimesUpdated)),
            Self::HasActiveGroup => i64::from(complex().is_some_and(|u| u.complex.mActiveGroup.is_some())),
            Self::Height => complex().map_or(0, |u| i64::from(u.complex.mHeight.to_bits())),
            Self::Valid => i64::from(x.rts.mIsValid),
            Self::CollisionFlag => i64::from(cx.mIsCollidable),
            Self::Planet => complex().map_or(0, |u| i64::from(u.complex.mPlanetID)),
            Self::Technology(index) => i64::from(cx.mBuildQueue[index].mTechnology),
            Self::Cargo(index) => linked(cx.mCargo[index]),
            Self::CargoId(index) => {
                cx.mCargo[index].and_then(|id| units.get(id)).map_or(0, |u| i64::from(u.rts.mUnitID))
            }
            Self::BuildTarget(index) => linked(cx.mCitizenBuildQueue[index]),
            Self::HeldByUnit(index) => i64::from(
                cx.mHeldUnits[index].and_then(|id| units.get(id)).is_some_and(|held| held.complex.mHolder == Some(id)),
            ),
            Self::CollisionTile(first) => i64::from(if first { cx.mCollisionTile.mX } else { cx.mCollisionTile.mY }),
            Self::ContactMissing(other) => i64::from(!x.has_contact(other)),
            Self::FindHeld(other) => {
                let target = rec::unit_id_in(world, other);
                cx.mHeldUnits.iter().position(|&held| held == target).map_or(-1, |i| i as i64)
            }
            Self::Range => stats().map_or(0, |s| i64::from(s.mRange.to_bits())),
            Self::Scale => stats().map_or(0, |s| i64::from(s.mScale.to_bits())),
            Self::FiresOverWalls => stats().map_or(0, |s| i64::from(s.mCanFireOverWalls)),
            Self::Attack => stats().map_or(0, |s| i64::from(s.mAttack.to_bits())),
            Self::MaxVelocity => stats().map_or(0, |s| i64::from(s.mMaxVelocity.to_bits())),
            Self::MaxHitPoints => stats().map_or(0, |s| i64::from(s.mMaxHitPoints)),
            Self::AreaEffect => stats().map_or(0, |s| i64::from(s.mAreaEffect.to_bits())),
        }
    }
}

pub(super) enum Link {
    Owner,
    GatheredResource,
    PreviousPart,
    NextPart,
    BlockingUnit,
    LastResource,
    Holder,
    Mine,
    HomeBase,
    LastAttacker,
    Container,
    AppendHeld,
    AppendCargo,
    CargoAt(usize),
    AppendTarget,
    PrependTarget,
}

pub(super) enum Change {
    HeroesInProduction(i32),
    Link(Link, u64),
    PreviousNext(bool),
    Stop,
    Field(Field),
}

/// Local edits require only the unit, including contact and queue changes.
pub(super) enum Field {
    Sound(Option<SoundInstanceHandle>),
    PatrolGroup(Option<PatrolGroupId>),
    TimeWarp,
    ClearHeal,
    ClearConversion,
    ClearFire,
    Invalidate,
    ClearGoal,
    ClearActiveGoal,
    ClearAnimationTime,
    ClearShiftQueued,
    ClearTurrets,
    ClearOrbitals,
    NewOrbitals,
    ClearWheels,
    NewWheels,
    ClearCloakedTime,
    ClearCloakable,
    ClearCloaked,
    ResetEffectCount,
    CountEffect,
    ClearGarrison,
    ClearCollision,
    ClearHeld,
    ClearBuildTargets,
    ClearIgnored,
    ClearQueue,
    PopQueue,
    Research(i32),
    Foundation(bool),
    ProductionTime(i32),
    Animation(u32),
    PauseAnimation(bool),
    CargoRoom(i32),
    GarrisonCount(i32),
    GarrisonPopulation(i32),
    WaterState(i32),
    OrbitalCount(u32),
    WheelCount(u32),
    Disabled(bool),
    DisabledReason(u32),
    CamouflageTimer(u32),
    U32C(u32),
    Growth(f32),
    CollisionRadius(f32),
    ReloadTimer(i32),
    Tinted(bool),
    Built(bool),
    Paid,
    NewTurrets(usize),
    ResetTurret(usize),
    ResetWheel(usize),
    RemoveHeld(usize),
    RemoveCargo(usize),
    RemoveTarget(usize),
    RemoveProduction(usize),
    PrependProduction(EeUnitsProductionEntry),
    AppendProduction(EeUnitsProductionEntry),
    QueueTechnology(usize, i32),
    AddContact(u64),
    RemoveContact(u64),
}

impl Change {
    pub(super) fn apply(self, world: &mut World, handle: u64) -> i64 {
        let Some(id) = rec::unit_id_in(world, handle) else { return 0 };
        // Resolve links and stats before taking the mutable unit reference.
        // This permits self-links without aliasing and avoids a nested World read.
        match self {
            Self::HeroesInProduction(value) => {
                if let Some(pid) = world.units().get(id).and_then(|x| x.rts.mPlayer) {
                    if let Some(player) = world.player_mut(pid) {
                        player.fields.mNumHeroesInProduction = value;
                    }
                }
            }
            Self::Link(field, target) => {
                let link = rec::unit_id_in(world, target);
                let Some(x) = world.units_mut().get_mut(id) else { return 0 };
                let cx = &mut x.complex;
                match field {
                    Link::Owner => cx.mOwner = link,
                    Link::GatheredResource => cx.mGatheredResource = link,
                    Link::PreviousPart => cx.mPreviousPart = link,
                    Link::NextPart => cx.mNextPart = link,
                    Link::BlockingUnit => cx.mBlockingUnit = link,
                    Link::LastResource => cx.mLastResource = link,
                    Link::Holder => cx.mHolder = link,
                    Link::Mine => cx.mMine = link,
                    Link::HomeBase => cx.mHomeBase = link,
                    Link::LastAttacker => cx.mLastAttacker = link,
                    Link::Container => cx.mContainer = link,
                    Link::AppendHeld => cx.mHeldUnits.push(link),
                    Link::AppendCargo => cx.mCargo.push(link),
                    Link::CargoAt(index) => cx.mCargo[index] = link,
                    Link::AppendTarget => cx.mCitizenBuildQueue.push(link),
                    Link::PrependTarget => cx.mCitizenBuildQueue.insert(0, link),
                }
            }
            Self::PreviousNext(set) => {
                let units = world.units_mut();
                if let Some(prev) = units.get(id).and_then(|x| x.complex.mPreviousPart).and_then(|id| units.get_mut(id))
                {
                    prev.complex.mNextPart = set.then_some(id);
                }
            }
            Self::Stop => {
                let stats = world.units().get(id).and_then(|x| x.unit.mStats);
                let bc = world.upgrade(crate::ids::StatsHandle::opt_u64(stats)).map_or(0.0, |s| s.fields.mBC);
                if let Some(x) = world.units_mut().get_mut(id) {
                    crate::units::cu_inline::set_velocity(&mut x.complex, bc, 0.0);
                }
            }
            Self::Field(field) => {
                if let Some(record) = world.units_mut().get_mut(id) {
                    return field.apply(record);
                }
            }
        }
        0
    }
}

impl Field {
    fn apply(self, record: &mut crate::world::Unit) -> i64 {
        let cx = &mut record.complex;
        match self {
            Self::Sound(value) => cx.mSound = value,
            Self::PatrolGroup(value) => cx.mPatrolGroup = value,
            Self::TimeWarp => cx.mColor = ee_base::math::types::GeColor { red: 0.2, green: 0.2, blue: 1.0 },
            Self::ClearHeal => cx.mHealEffect.mValue = u32::MAX,
            Self::ClearConversion => cx.mConversionEffect.mValue = u32::MAX,
            Self::ClearFire => cx.mFireEffect.mValue = 0,
            Self::Invalidate => record.rts.mIsValid = false,
            Self::ClearGoal => cx.mGoalState = None,
            Self::ClearActiveGoal => cx.mActiveGoal = None,
            Self::ClearAnimationTime => cx.mAnimationTime = 0,
            Self::ClearShiftQueued => cx.mHasShiftQueuedBuild = false,
            Self::ClearTurrets => cx.mTurretAngles.clear(),
            Self::ClearOrbitals => cx.mOrbitals.clear(),
            Self::NewOrbitals => cx.mOrbitals = vec![Default::default(); cx.mNumOrbitals as usize],
            Self::ClearWheels => cx.mWheels.clear(),
            Self::NewWheels => cx.mWheels = vec![Default::default(); cx.mNumWheels as usize],
            Self::ClearCloakedTime => cx.mCloaked = 0,
            Self::ClearCloakable => cx.mIsCloakable = false,
            Self::ClearCloaked => cx.mIsCloaked = false,
            Self::ResetEffectCount => cx.mNumAreaEffects = 0,
            Self::CountEffect => cx.mNumAreaEffects = cx.mNumAreaEffects.wrapping_add(1),
            Self::ClearGarrison => crate::units::u12a_small::clear_garrison(cx),
            Self::ClearCollision => crate::units::u12a_small::clear_collision_state(cx),
            Self::ClearHeld => cx.mHeldUnits.clear(),
            Self::ClearBuildTargets => cx.mCitizenBuildQueue.clear(),
            Self::ClearIgnored => cx.mIgnoredTargets.clear(),
            Self::ClearQueue => cx.mBuildQueue.clear(),
            Self::PopQueue => {
                cx.mBuildQueue.pop().expect("nonempty production queue");
            }
            Self::Research(value) => cx.mCurrentResearch = value,
            Self::Foundation(value) => cx.mIsFoundation = value,
            Self::ProductionTime(value) => cx.mProductionTime = value,
            Self::Animation(value) => cx.mAnimation = value,
            Self::PauseAnimation(value) => cx.mIsAnimationPaused = value,
            Self::CargoRoom(value) => cx.mCargoRoom = value,
            Self::GarrisonCount(value) => cx.mGarrisonCount = value,
            Self::GarrisonPopulation(value) => cx.mGarrisonPopulation = value,
            Self::WaterState(value) => cx.mWaterState = value,
            Self::OrbitalCount(value) => cx.mNumOrbitals = value,
            Self::WheelCount(value) => cx.mNumWheels = value,
            Self::Disabled(value) => cx.mIsDisabled = value,
            Self::DisabledReason(value) => cx.mDisabledReason = value,
            Self::CamouflageTimer(value) => cx.mCamouflageTimer = value,
            Self::U32C(value) => cx.mU32C = value,
            Self::Growth(value) => cx.mGrowth = value,
            Self::CollisionRadius(value) => cx.mCollisionRadius = value,
            Self::ReloadTimer(value) => cx.mReloadTimer = value,
            Self::Tinted(value) => cx.mIsTinted = value,
            Self::Built(value) => cx.mIsBuilt = value,
            Self::Paid => cx.mIsPaidFor = true,
            Self::NewTurrets(value) => cx.mTurretAngles = vec![0.0; value],
            Self::ResetTurret(value) => cx.mTurretAngles[value] = 0.0,
            Self::ResetWheel(value) => cx.mWheels[value].angle = 0.0,
            Self::RemoveHeld(value) => {
                cx.mHeldUnits.remove(value);
            }
            Self::RemoveCargo(value) => {
                cx.mCargo.remove(value);
            }
            Self::RemoveTarget(value) => {
                cx.mCitizenBuildQueue.remove(value);
            }
            Self::RemoveProduction(value) => {
                cx.mBuildQueue.remove(value);
            }
            Self::PrependProduction(value) => cx.mBuildQueue.insert(0, value),
            Self::AppendProduction(value) => cx.mBuildQueue.push(value),
            Self::QueueTechnology(index, tech) => cx.mBuildQueue[index].mTechnology = tech,
            Self::AddContact(value) => record.add_contact_head(value),
            Self::RemoveContact(value) => return i64::from(record.remove_contact(value)),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Unit, UnitClassUpgrade};

    fn run(world: &mut World, statement: Statement) -> i64 {
        match statement.decode().unwrap() {
            Access::Read(handle, query) => query.get(world, handle),
            Access::Write(handle, change) => change.apply(world, handle),
        }
    }

    #[test]
    fn stance_uses_the_correct_side_and_skips_unplaced_players() {
        let mut world = World::new();
        let mut add = |slot: u8| {
            let id = crate::ids::PlayerId::new(slot).unwrap();
            let mut p = Box::new(Player::new());
            p.rts.mPlayerID = u32::from(slot);
            p.saved.mEnemies[2] = 7;
            world.set_player(id, p);
            let mut record = Box::new(Unit::new(true));
            record.rts.mPlayer = Some(id);
            let (_, unit) = world.units_mut().insert(record, true);
            (unit, world.player_handle(id), id)
        };
        let (a, pa, _) = add(1);
        let (b, pb, second) = add(2);
        let check = |world: &mut World, op, unit, a| run(world, Statement { op, unit, a, b: 0, c: 0 });
        assert_eq!(Query::Stance(b).get(&world, a), 7);
        assert_eq!(Query::StanceToward(pb).get(&world, a), 7);
        assert_eq!(Query::HasHuman.get(&world, a), 0);
        assert_eq!(check(&mut world, EE_UNITS_CU_ENEMY_STATE, b, pa), 7);
        assert_eq!(check(&mut world, EE_UNITS_CU_HOSTILE, a, b), 1);
        assert_eq!(check(&mut world, EE_UNITS_CU_HOSTILE, b, a), 0);
        assert_eq!(check(&mut world, EE_UNITS_CU_HOSTILE, b, b), 0);
        assert_eq!(check(&mut world, EE_UNITS_CU_PLAYER_IS_FRIEND, b, pb), 1);
        assert_eq!(check(&mut world, EE_UNITS_CU_PLAYER_IS_FRIEND, a, pb), 0);
        world.take_player(second);
        assert_eq!(Query::Stance(b).get(&world, a), 0);
        assert_eq!(check(&mut world, EE_UNITS_CU_PLAYER_IS_FRIEND, a, pb), 1);
        assert_eq!(check(&mut world, EE_UNITS_CU_PLAYER_IS_FRIEND, 0, pa), 1);
    }

    #[test]
    fn protection_reads_the_linked_complex_unit() {
        let mut world = World::new();
        let mut linked = Box::new(Unit::new(true));
        linked.complex.mIsDisabled = true;
        linked.complex.mDisabledReason = 0x1c;
        let (id, _) = world.units_mut().insert(linked, true);
        let mut record = Box::new(Unit::new(false));
        record.unit.mComplexUnit = Some(id);
        let (_, unit) = world.units_mut().insert(record, false);
        assert_eq!(Query::ComplexDisabled.get(&world, unit), 1);
        assert_eq!(Query::ComplexProtected.get(&world, unit), 1);
        world.units_mut().get_mut(id).unwrap().complex.mDisabledReason = 0;
        assert_eq!(Query::ComplexProtected.get(&world, unit), 0);
    }

    #[test]
    fn stop_reads_the_velocity_floor_from_the_supplied_world() {
        let mut world = World::new();
        let mut upgrade = UnitClassUpgrade::new(None);
        upgrade.fields.mBC = 3.5;
        upgrade.fields.mRange = 9.25;
        let stats = world.register_upgrade(upgrade);
        let mut record = Box::new(Unit::new(true));
        record.unit.mStats = crate::ids::StatsHandle::from_raw(stats as usize);
        record.complex.mVelocity = 8.0;
        let (id, unit) = world.units_mut().insert(record, true);
        let statement = |op| Statement { op, unit, a: 0, b: 0, c: 0 };
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_STATS_RANGE)), i64::from(9.25f32.to_bits()));
        run(&mut world, statement(EE_UNITS_CU_STOP));
        let cx = &world.units().get(id).unwrap().complex;
        assert_eq!((cx.mVelocity, cx.mF21C), (0.0, 3.5));
        world.remove_upgrade(stats);
        run(&mut world, statement(EE_UNITS_CU_STOP));
        assert_eq!(world.units().get(id).unwrap().complex.mF21C, 0.0);
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_STATS_RANGE)), 0);
    }

    #[test]
    fn linked_parts_handle_self_links_and_retired_slots() {
        let mut world = World::new();
        let (_, unit) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let (other_id, other) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let statement = |op, a| Statement { op, unit, a, b: 0, c: 0 };
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_SAME_PLAYER, other)), 1);
        run(&mut world, statement(EE_UNITS_CU_SET_PREVIOUS_PART, unit));
        run(&mut world, statement(EE_UNITS_CU_SET_PREVIOUS_NEXT_THIS, 0));
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_PREVIOUS_NEXT, 0)) as u64, unit);
        run(&mut world, statement(EE_UNITS_CU_SET_PREVIOUS_PART, other));
        run(&mut world, statement(EE_UNITS_CU_SET_PREVIOUS_NEXT_THIS, 0));
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_PART_NEXT, other)) as u64, unit);
        world.units_mut().remove(other_id);
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_PREVIOUS_PART, 0)), 0);
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_PREVIOUS_NEXT, 0)), 0);
        assert!(statement(EE_UNITS_CU_HELD_DEREFERENCE, 0).decode().is_none());
    }

    #[test]
    fn queues_keep_signed_technology_and_normalize_flags() {
        let mut world = World::new();
        let (_, unit) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let statement = |op, b, c| Statement { op, unit, a: 0, b, c };
        run(&mut world, statement(EE_UNITS_CU_QUEUE_PUSH_BACK, 22, 0));
        run(&mut world, statement(EE_UNITS_CU_QUEUE_PUSH_FRONT, -77, -1));
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_QUEUE_FRONT_TECHNOLOGY, 0, 0)), -77);
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_QUEUE_FRONT_FLAG, 0, 0)), 1);
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_QUEUE_BACK_TECHNOLOGY, 0, 0)), 22);
        run(&mut world, statement(EE_UNITS_CU_QUEUE_SET_TECHNOLOGY_AT, 1, 33));
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_QUEUE_BACK_TECHNOLOGY, 0, 0)), 33);
        assert_eq!(run(&mut world, statement(EE_UNITS_CU_QUEUE_SIZE, 0, 0)), 2);
    }
}
