//! Typed record operations. Only plain reads and stores run under the world borrow.
use crate::ids::{PatrolGroupId, SoundInstanceHandle};
use crate::units::rec;
use crate::world::unit_fields::EeUnitsProductionEntry;
use crate::world::Player;
use crate::World;

/// A final release needs the virtual destructor after dropping the arena
/// borrow. Only surviving units can be inspected immediately.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) enum Release<R> {
    Retained(R),
    Complex(super::cu_life::PendingModelRelease),
    Simple,
}

impl super::step::UnitStep<'_> {
    /// Consecutive stores use the same resolved generation. Reacquire a
    /// step after any operation that invokes the host or releases a unit.
    pub(super) fn change(&mut self, change: Change) -> bool {
        let key = self.key.filter(|id| self.world.units().get(*id).is_some());
        change.apply_to(self.world, self.handle, key)
    }

    pub(super) fn retain(&mut self) -> Option<crate::ids::UnitId> {
        let id = self.key?;
        self.world.units_mut().add_holder(id)?;
        Some(id)
    }

    /// Prepare the first FreeNode immediately on the final complex release.
    /// The model and its callbacks are handled after leaving this step.
    pub(super) fn release<R>(
        self,
        inspect: impl FnOnce(&crate::world::unit::Units, &crate::world::unit::Unit) -> R,
    ) -> Option<Release<R>> {
        let id = self.key?;
        let units = self.world.units_mut();
        let holders = units.release_holder(id)?;
        let unit = units.get(id)?;
        Some(if holders != 0 {
            Release::Retained(inspect(units, unit))
        } else if unit.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            Release::Complex(super::cu_life::PendingModelRelease::free_parts(self))
        } else {
            Release::Simple
        })
    }
}

pub(super) fn production_entry(technology: i64, flag: i64) -> EeUnitsProductionEntry {
    EeUnitsProductionEntry { mTechnology: technology as i32, mFlag: i32::from(flag != 0) }
}

const CU_VIEW_CATEGORY_AIRPLANE: u32 = 3;
const CU_VIEW_CATEGORY_PLANET_SPACESHIP: u32 = 34;
const CU_VIEW_CATEGORY_SUBMERGED_NAVAL: u32 = 10;
const CU_VIEW_CATEGORY_SEA_ANIMAL: u32 = 27;

/// Fields shared between lookups by unit, class handle and class table slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ClassField {
    Inactive,
    UnitType,
    UnsignedType,
    Category,
    Circles,
    AirTrafficType,
    HasDeathSpawn,
    HasRemains,
    IsProjectile,
    GarrisonCapacity,
    TileSize,
    Domains,
    WaterKind,
    IsWall,
    ShootsHigh,
    IsMelee,
    Family,
    Pitches,
    Rolls,
    Weight,
    Handle,
    Technology,
    #[cfg(test)]
    AiKind,
    AirCategory,
}
impl ClassField {
    fn get(self, cls: &crate::world::UnitClass) -> i64 {
        match self {
            Self::Inactive => i64::from(cls.fields.mIsInactive),
            Self::UnitType => i64::from(cls.fields.mUnitType as i32),
            Self::UnsignedType => i64::from(cls.fields.mUnitType),
            Self::Category => i64::from(cls.fields.mCategory),
            Self::Circles => {
                i64::from(matches!(cls.fields.mCategory, CU_VIEW_CATEGORY_AIRPLANE | CU_VIEW_CATEGORY_PLANET_SPACESHIP))
            }
            Self::AirTrafficType => i64::from(cls.fields.mAirTrafficType),
            Self::HasDeathSpawn => i64::from(cls.links.mDeathSpawnClass.is_some()),
            Self::HasRemains => i64::from(cls.links.mRemainsClass.is_some()),
            Self::IsProjectile => i64::from(cls.fields.mIsProjectile),
            Self::GarrisonCapacity => i64::from(cls.fields.mGarrisonCapacity),
            Self::TileSize => i64::from(cls.fields.mTileSize),
            Self::Domains => i64::from(cls.fields.mDomains),
            Self::WaterKind => i64::from(cls.fields.mWaterKind),
            Self::IsWall => i64::from(cls.fields.mIsWall),
            Self::ShootsHigh => i64::from(cls.fields.mShootsHigh),
            Self::IsMelee => i64::from(cls.fields.mIsMelee),
            Self::Family => i64::from(cls.fields.mFamily),
            Self::Pitches => i64::from(cls.fields.mPitchesWithTerrain),
            Self::Rolls => i64::from(cls.fields.mRollsWithTerrain),
            Self::Weight => i64::from(cls.fields.mWeight),
            Self::Handle => cls.as_handle() as i64,
            Self::Technology => i64::from(cls.fields.mTechnology),
            #[cfg(test)]
            Self::AiKind => i64::from(cls.fields.mAIKind),
            Self::AirCategory => i64::from(matches!(
                cls.fields.mCategory,
                CU_VIEW_CATEGORY_SUBMERGED_NAVAL | CU_VIEW_CATEGORY_SEA_ANIMAL
            )),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Query {
    WorldClearing,
    UnitSet(u32),
    SetHasType(u64),
    InUnitSet(u32),
    NumPlayers,
    PlayerAt(u16),
    ComplexCommand,
    ComplexLocation(usize),
    ProjectileClass,
    BuildQueueIndex(u64),
    Class(ClassField),
    SelectedClass(u64, ClassField),
    LookupClass(i32),
    AtcCargoRoom(u64),
    Stance(u64),
    EnemyState(u64),
    StanceToward(u64),
    Hostile(u64),
    Friend(u64),
    HasComputer,
    InSpace,
    ComplexDisabled,
    ComplexProtected,
    IsHuman,
    Selected,
    #[cfg(test)]
    TownCount,
    #[cfg(test)]
    TownAt(usize),
    SamePlayer(u64),
    SameType(u64),
    SameTileSize(u64),
    VitalBuildings,
    Capitols,
    #[cfg(test)]
    HeroesInProduction,
    #[cfg(test)]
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
    #[cfg(test)]
    NoHealEffect,
    #[cfg(test)]
    NoConversion,
    #[cfg(test)]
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
    #[cfg(test)]
    BackTech,
    CargoRoom,
    GarrisonCount,
    GarrisonPopulation,
    CargoCount,
    TileX,
    TileY,
    IdleOffMap,
    Disabled,
    HasCloakTime,
    #[cfg(test)]
    CloakTime,
    Cloakable,
    Cloaked,
    #[cfg(test)]
    GatheredValid,
    PreviousNext,
    HasClass,
    Collidable,
    Deletable,
    #[cfg(test)]
    HeldCount,
    TargetCount,
    UnitId,
    TimesUpdated,
    HasActiveGroup,
    Height,
    #[cfg(test)]
    Valid,
    CollisionFlag,
    Planet,
    Technology(usize),
    Cargo(usize),
    Passenger(i64),
    PassengerIndex(i64),
    BuildTarget(usize),
    #[cfg(test)]
    HeldByUnit(usize),
    ContactMissing(u64),
    FindHeld(u64),
    FiresOverWalls,
    MaxHitPoints,
}

// The enemies table is directional and indexed by the target's saved ID.
// Only placed players can participate in this lookup.
fn stance(from: Option<&Player>, to: Option<&Player>) -> i64 {
    match (from, to) {
        (Some(a), Some(b)) => i64::from(a.saved.mEnemies[b.raw_id() as usize]),
        _ => 0,
    }
}

/// Read exactly one record under the World borrow. Numeric fields retain their
/// native representation until the out-of-sync checksum or mock recorder.
pub trait RecordQuery: Copy {
    type Value;
    fn resolve(self, world: &World, unit: u64) -> Self::Value;
    #[cfg(not(test))]
    fn live(self, unit: u64) -> Self::Value {
        crate::world::game_hooks::with_world(|world| self.resolve(world, unit))
    }
    #[cfg(test)]
    fn recorded(self, peer: Option<u64>, read: impl FnMut(Trace, u64, i64) -> i64) -> Self::Value;
}

/// Keep the session stream alive until after the record borrow ends.
/// A draw may invoke the trace observer, which can inspect the simulation.
pub(super) enum PendingDraw {
    Stream(std::sync::Arc<ee_base::random::RandomStream>),
    #[cfg(test)]
    Recorded(f32),
}

impl PendingDraw {
    pub(super) fn generate(self) -> f32 {
        match self {
            Self::Stream(random) => random.generate(),
            #[cfg(test)]
            Self::Recorded(value) => value,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FloatField {
    Scale,
    InnerSphere,
    CruiseAltitude,
    ComplexScale,
    Growth,
    #[cfg(test)]
    Radius,
    Range,
    Attack,
    MaxVelocity,
    AreaEffect,
    LineOfSight,
    InverseMaxVelocity,
    ConversionResistance,
}

#[cfg(not(test))]
impl RecordQuery for crate::tech::area_effect::UnitEffectList {
    type Value = Option<crate::tech::area_records::AreaLinks>;
    fn resolve(self, world: &World, unit: u64) -> Self::Value {
        crate::tech::area_records::AreaLinks::capture(world, unit, self)
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub(super) struct AreaChecksum(pub crate::tech::area_effect::UnitEffectList, pub usize);

#[cfg(not(test))]
impl RecordQuery for AreaChecksum {
    type Value = i32;
    fn resolve(self, world: &World, unit: u64) -> i32 {
        let u = rec::unit_in(world, unit).expect("live effect owner");
        let handle = self.0.get(&u.complex).items()[self.1];
        crate::tech::area_records::AreaRecords::checksum_in(world, handle)
    }
}

impl RecordQuery for FloatField {
    type Value = f32;
    fn resolve(self, world: &World, unit: u64) -> f32 {
        let Some(u) = rec::unit_in(world, unit) else { return 0.0 };
        let class = || world.class(u.unit.mUnitClass?);
        let stats = || world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)).map(|s| &s.fields);
        match self {
            Self::Scale => stats().map_or(0.0, |s| s.mScale),
            Self::InnerSphere => class().map_or(0.0, |c| c.fields.mInnerCollisionSphere),
            Self::CruiseAltitude => class().map_or(0.0, |c| c.fields.mCruiseAltitude),
            Self::ComplexScale => {
                u.unit.mComplexUnit.and_then(|id| world.units().get(id)).map_or(0.0, |c| c.physical_model.scale)
            }
            Self::Growth => u.complex.mGrowth,
            #[cfg(test)]
            Self::Radius => u.complex.mCollisionRadius,
            Self::Range => stats().map_or(0.0, |s| s.mRange),
            Self::Attack => stats().map_or(0.0, |s| s.mAttack),
            Self::MaxVelocity => stats().map_or(0.0, |s| s.mMaxVelocity),
            Self::AreaEffect => stats().map_or(0.0, |s| s.mAreaEffect),
            Self::LineOfSight => stats().map_or(0.0, |s| s.mLineOfSight),
            Self::InverseMaxVelocity => stats().map_or(0.0, |s| s.mInverseMaxVelocity),
            Self::ConversionResistance => stats().map_or(0.0, |s| s.mConversionResistance),
        }
    }

    #[cfg(test)]
    fn recorded(self, peer: Option<u64>, mut read: impl FnMut(Trace, u64, i64) -> i64) -> f32 {
        let field = self;
        let key = peer.unwrap_or(0);
        let trace = if peer.is_some() { Trace::PeerFloat(field) } else { Trace::ReadFloat(field) };
        f32::from_bits(read(trace, key, 0) as u32)
    }
}

/// A cargo death checks the passenger's part link but classifies the
/// transport's replacement. Only the leading part can affect statistics.
#[derive(Clone, Copy)]
pub(super) struct DeathSwap(pub Option<u64>);

impl RecordQuery for DeathSwap {
    type Value = Option<i32>;

    fn resolve(self, world: &World, unit: u64) -> Self::Value {
        if Query::PreviousPart.get(world, self.0.unwrap_or(unit)) != 0 || world.shared.shutting_down() {
            return None;
        }
        Some(crate::app::active::swap_kind(world, unit))
    }

    #[cfg(test)]
    fn recorded(self, _: Option<u64>, mut read: impl FnMut(Trace, u64, i64) -> i64) -> Self::Value {
        if Query::PreviousPart.recorded(self.0, &mut read) != 0 || read(Trace::ShuttingDown, 0, 0) != 0 {
            return None;
        }
        Some(read(Trace::SwapKind, 0, 0) as i32)
    }
}

impl RecordQuery for Query {
    type Value = i64;
    #[cfg(test)]
    fn recorded(self, peer: Option<u64>, mut read: impl FnMut(Trace, u64, i64) -> i64) -> i64 {
        let (key, a, b) = self.trace(peer);
        read(key, a, b)
    }
    fn resolve(self, world: &World, unit: u64) -> i64 {
        self.get(world, unit)
    }
}
impl Query {
    pub(super) fn get(self, world: &World, handle: u64) -> i64 {
        // Explicit handles and table slots do not require a live source unit.
        let source = || rec::unit_in(world, handle);
        let selected = |other| {
            if other != 0 {
                world.unit_classes().by_handle(other)
            } else {
                world.class(source()?.unit.mUnitClass?)
            }
        };
        let player =
            |handle| rec::unit_in(world, handle).and_then(|u| u.rts.mPlayer).map_or(0, |id| world.player_handle(id));
        let units = world.units();
        match self {
            Self::WorldClearing => {
                return crate::world::WorldView::from_world(world).map_or(0, |v| i64::from(v.clearing()))
            }
            Self::UnitSet(index) => return crate::app::unit_sets::set_handle_in(world, index as usize) as i64,
            Self::InUnitSet(index) => {
                return i64::from(crate::units::UnitMembership { unit: handle, index: index as usize }.resolve(world));
            }
            Self::SetHasType(id) => {
                let ty = units
                    .get_by_handle(handle)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .map_or(0, |c| c.fields.mUnitType);
                return i64::from(crate::app::unit_sets::contains_handle_in(world, id, ty));
            }
            Self::NumPlayers => {
                return crate::world::WorldView::from_world(world).map_or(0, |v| i64::from(v.rts().get().mNumPlayers))
            }
            Self::PlayerAt(slot) => {
                return crate::ids::PlayerId::from_index(usize::from(slot))
                    .filter(|_| slot < 17)
                    .and_then(|id| world.player(id))
                    .map_or(0, |p| p.as_handle() as i64)
            }
            Self::BuildQueueIndex(other) => {
                let target = units.id_of_handle(other);
                return units
                    .get_by_handle(handle)
                    .and_then(|u| u.complex.mCitizenBuildQueue.iter().position(|&t| t == target))
                    .map_or(-1, |i| i as i64);
            }
            Self::Class(field) => return selected(0).map_or(0, |cls| field.get(cls)),
            Self::SelectedClass(other, field) => return selected(other).map_or(0, |cls| field.get(cls)),
            Self::LookupClass(index) => {
                return u16::try_from(index)
                    .ok()
                    .and_then(|id| world.class(crate::ids::ClassId::new(id)))
                    .map_or(0, |cls| cls.as_handle() as i64)
            }
            Self::InSpace => {
                let tile = |axis: f32| i64::from(ee_base::math::um::floor_unsigned(axis) as i32);
                let (x, y) = source().map_or((0, 0), |u| {
                    let m = &u.physical_model.location.m;
                    (tile(m[0][3]), tile(m[1][3]))
                });
                // The published map may differ from the active map during load.
                return i64::from(
                    crate::world::WorldView::from_world(world)
                        .and_then(|w| w.map())
                        .and_then(|map| map.tile(x, y))
                        .is_some_and(|t| t.terrain_type() == 12),
                );
            }
            Self::AtcCargoRoom(other) => {
                return selected(other)
                    .and_then(|cls| {
                        let slot = usize::try_from(i64::from(cls.fields.mAirTrafficType) - 1).ok()?;
                        let owner = world.player_by_handle(rec::player_handle_in(world, source()?.rts.mPlayer))?;
                        let control = owner.objects.mAirTraffic.get(slot).copied().flatten()?;
                        let atc = world.atcs().get(control)?;
                        Some(i64::from(atc.max_cargo.wrapping_sub(atc.used_cargo)))
                    })
                    .unwrap_or(0)
            }
            _ => {}
        }
        let Some(x) = rec::unit_in(world, handle) else {
            return match self {
                Self::SamePlayer(other) => i64::from(player(other) == 0),
                Self::ContactMissing(_) | Self::Friend(_) => 1,
                Self::FindHeld(_) | Self::PassengerIndex(_) => -1,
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
        #[cfg(test)]
        let lists = || registered()?.lists.as_deref();
        let classes = |other| {
            let left = world.class(x.unit.mUnitClass?)?;
            let right = world.class(rec::unit_in(world, other)?.unit.mUnitClass?)?;
            Some((left, right))
        };
        match self {
            Self::ComplexCommand => x
                .unit
                .mComplexUnit
                .and_then(|id| crate::world::UnitView::from_world_id(world, id))
                .map_or(0, |x| i64::from(x.command_type())),
            Self::ComplexLocation(axis) => {
                complex().map_or(0, |x| i64::from(x.physical_model.location.m[axis.min(2)][3].to_bits()))
            }
            Self::ProjectileClass => x
                .unit
                .mUnitClass
                .and_then(|id| world.class(id))
                .and_then(|class| world.class(class.links.mProjectileClass?))
                .map_or(0, |cls| cls.as_handle() as i64),
            Self::WorldClearing
            | Self::UnitSet(_)
            | Self::SetHasType(_)
            | Self::InUnitSet(_)
            | Self::NumPlayers
            | Self::PlayerAt(_)
            | Self::BuildQueueIndex(_)
            | Self::Class(_)
            | Self::SelectedClass(..)
            | Self::LookupClass(_)
            | Self::InSpace
            | Self::AtcCargoRoom(..) => unreachable!(),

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
            Self::IsHuman => i64::from(registered().is_some_and(Player::is_human)),
            Self::Selected => {
                let selected = owner().and_then(|p| world.groups().get_raw(p.objects.mSelectedGroup.raw() as u64));
                i64::from(selected.is_some_and(|group| group.units.contains(&units.handle_of_opt(x.unit.mComplexUnit))))
            }
            #[cfg(test)]
            Self::TownCount => lists().map_or(0, |l| {
                use crate::units::player_lists::PlayerList;
                i64::from(l[PlayerList::Towns].len() as u32)
            }),
            #[cfg(test)]
            Self::TownAt(index) => lists().map_or(0, |l| {
                use crate::units::player_lists::PlayerList;
                l[PlayerList::Towns].get(index).copied().unwrap_or(0) as i64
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
            #[cfg(test)]
            Self::HeroesInProduction => owner().map_or(0, |p| i64::from(p.fields.mNumHeroesInProduction)),
            #[cfg(test)]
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
            #[cfg(test)]
            Self::NoHealEffect => i64::from(cx.mHealEffect.mValue == u32::MAX),
            #[cfg(test)]
            Self::NoConversion => i64::from(cx.mConversionEffect.mValue == u32::MAX),
            #[cfg(test)]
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
            #[cfg(test)]
            Self::BackTech => i64::from(cx.mBuildQueue.last().expect("nonempty production queue").mTechnology),
            Self::CargoRoom => i64::from(cx.mCargoRoom),
            Self::GarrisonCount => i64::from(cx.mGarrisonCount),
            Self::GarrisonPopulation => i64::from(cx.mGarrisonPopulation),
            Self::CargoCount => cx.mCargo.len() as i64,
            Self::TileX => i64::from(x.rts.mTileX),
            Self::TileY => i64::from(x.rts.mTileY),
            Self::IdleOffMap => i64::from(cx.mGoalState.is_some_and(|id| {
                // A stale state still requires going idle. Only a live cast
                // of this technology continues off map.
                !world.goals().get(id).is_some_and(|g| {
                    g.kind == crate::unit_ids::EEUnitGoalKind::kGoalCastCalamity as u8
                        && matches!(&g.state,crate::world::GoalKind::Calamity(c) if c.technology()==0x77c)
                })
            })),
            Self::Disabled => i64::from(cx.mIsDisabled),
            Self::HasCloakTime => i64::from(cx.mCloaked > 0),
            #[cfg(test)]
            Self::CloakTime => i64::from(cx.mCloaked),
            Self::Cloakable => i64::from(cx.mIsCloakable),
            Self::Cloaked => i64::from(cx.mIsCloaked),
            #[cfg(test)]
            Self::GatheredValid => i64::from(
                cx.mGatheredResource.and_then(|id| units.get(id)).is_some_and(|resource| resource.rts.mIsValid),
            ),
            Self::PreviousNext => {
                linked(cx.mPreviousPart.and_then(|id| units.get(id)).and_then(|p| p.complex.mNextPart))
            }
            Self::HasClass => i64::from(x.unit.mUnitClass.is_some()),
            Self::Collidable => i64::from(cx.mIsCollidable != 0),
            Self::Deletable => i64::from(cx.mIsDeletable),
            #[cfg(test)]
            Self::HeldCount => cx.mHeldUnits.len() as i64,
            Self::TargetCount => cx.mCitizenBuildQueue.len() as i64,
            Self::UnitId => i64::from(x.rts.mUnitID as i32),
            Self::TimesUpdated => complex().map_or(0, |u| i64::from(u.complex.mTimesUpdated)),
            Self::HasActiveGroup => i64::from(complex().is_some_and(|u| u.complex.mActiveGroup.is_some())),
            Self::Height => complex().map_or(0, |u| i64::from(u.complex.mHeight.to_bits())),
            #[cfg(test)]
            Self::Valid => i64::from(x.rts.mIsValid),
            Self::CollisionFlag => i64::from(cx.mIsCollidable),
            Self::Planet => complex().map_or(0, |u| i64::from(u.complex.mPlanetID)),
            Self::Technology(index) => i64::from(cx.mBuildQueue[index].mTechnology),
            Self::Cargo(index) => linked(cx.mCargo[index]),
            Self::Passenger(saved) => passenger(units, x, saved).map_or(0, |(_, handle)| handle as i64),
            Self::PassengerIndex(saved) => passenger(units, x, saved).map_or(-1, |(index, _)| index as i64),
            Self::BuildTarget(index) => linked(cx.mCitizenBuildQueue[index]),
            #[cfg(test)]
            Self::HeldByUnit(index) => i64::from(
                cx.mHeldUnits[index]
                    .and_then(|id| units.get(id))
                    .is_some_and(|held| held.complex.mHolder == rec::unit_id_in(world, handle)),
            ),
            Self::ContactMissing(other) => i64::from(!x.has_contact(other)),
            Self::FindHeld(other) => {
                let target = rec::unit_id_in(world, other);
                cx.mHeldUnits.iter().position(|&held| held == target).map_or(-1, |i| i as i64)
            }
            Self::FiresOverWalls => stats().map_or(0, |s| i64::from(s.mCanFireOverWalls)),
            Self::MaxHitPoints => stats().map_or(0, |s| i64::from(s.mMaxHitPoints)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Link {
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
    HoldByGrowth,
    AppendCargo,
    CargoAt(usize),
    AppendTarget,
    PrependTarget,
}

pub enum Change {
    InitializeClass(u64),
    ReloadTimer {
        owner: Option<crate::ids::UnitId>,
        timer: i32,
    },
    /// Mark the new coordinates and decide whether the hidden-unit update
    /// must run before resolving the map tile.
    MoveCoordinates((i64, i64)),
    ReleaseExiting(u64),
    RestartSearch,
    /// Remove the slot, credit its weight and return whether a reference
    /// besides the transport remains before notifying the selected player.
    UnloadCargo {
        cargo: u64,
        index: usize,
    },
    RestoreBehavior,
    ResetLinks {
        has_class: bool,
    },
    #[cfg(test)]
    HeroesInProduction(i32),
    Link(Link, u64),
    PreviousNext(bool),
    Stop,
    PatrolGroup(u64),
    Field(Field),
}

/// Local edits require only the unit, including contact and queue changes.
pub enum Field {
    Sound(Option<SoundInstanceHandle>),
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
    ClearCloakedTime,
    ClearCloakable,
    ClearCloaked,
    ReplaceAffecting(crate::tech::area_effect::EeAreaEffectList),
    ResetEffectCount,
    CountEffect,
    ClearGarrison,
    ClearCollision,
    #[cfg(test)]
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
    Disabled(bool),
    DisabledReason(u32),
    CamouflageTimer(u32),
    U32C(u32),
    Growth(f32),
    CollisionRadius(f32),
    Tinted(bool),
    Built(bool),
    Paid,
    NewTurrets(usize),
    ResetTurret(usize),
    RemoveHeld(usize),
    RemoveTarget(usize),
    RemoveProduction(usize),
    PrependProduction(EeUnitsProductionEntry),
    AppendProduction(EeUnitsProductionEntry),
    QueueTechnology(usize, i32),
    AddContact(u64),
    RemoveContact(u64),
}

/// Match the first passenger in cargo order. A vacant or stale link has
/// the same zero ID and null handle as the individual cargo reads.
pub(super) fn passenger(
    units: &crate::world::unit::Units,
    carrier: &crate::world::Unit,
    saved: i64,
) -> Option<(usize, u64)> {
    carrier.complex.mCargo.iter().enumerate().find_map(|(i, &link)| {
        let candidate = link.and_then(|id| units.get(id)).map_or(0, |u| i64::from(u.rts.mUnitID));
        (candidate == saved).then(|| (i, units.handle_of_opt(link)))
    })
}

impl Change {
    pub(super) fn apply(self, world: &mut World, handle: u64) -> bool {
        let id = rec::unit_id_in(world, handle);
        self.apply_to(world, handle, id)
    }

    fn apply_to(self, world: &mut World, handle: u64, id: Option<crate::ids::UnitId>) -> bool {
        if let Self::PatrolGroup(route) = self {
            if let Some(unit) = id.and_then(|id| world.units_mut().get_mut(id)) {
                unit.complex.mPatrolGroup = PatrolGroupId::from_raw(route);
            }
            if route != 0 {
                world.patrol_groups_mut().get_raw_mut(route).expect("live patrol group handle").retain();
            }
            return false;
        }
        let retained = |cargo| {
            rec::unit_id_in(world, cargo).and_then(|id| world.units().holders(id)).is_some_and(|count| count > 1)
        };
        let Some(id) = id else {
            return matches!(self, Self::UnloadCargo { cargo, .. } if retained(cargo));
        };
        // Resolve links and stats before taking the mutable unit reference.
        // This permits self-links without aliasing and avoids a nested World read.
        match self {
            Self::ReloadTimer { owner, timer } => {
                if owner == Some(id) {
                    world.units_mut().get_mut(id).expect("resolved unit").complex.mReloadTimer = timer;
                }
            }
            Self::MoveCoordinates(to) => {
                const AIR: u8 = 1;
                let Some(unit) = world.units_mut().get_mut(id) else {
                    return false;
                };
                crate::units::eu_body::set_moved_coordinates(unit, to);
                let class = unit.unit.mUnitClass;
                return to.0 != crate::units::eu_body::OFF_MAP
                    && class.and_then(|id| world.class(id)).is_some_and(|c| {
                        let k = &c.fields;
                        k.mIsObstacle && k.mDomains & AIR == 0 && !k.mIsProjectile && k.mMaxVelocity == 0.
                    });
            }
            Self::RestartSearch => {
                let interval = world
                    .units()
                    .get(id)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .map_or(0, |cls| cls.fields.mTargetSearchInterval);
                let Some(u) = world.units_mut().get_mut(id) else { return false };
                u.complex.mTargetSearchTimer = interval;
            }
            Self::ReleaseExiting(plane) => {
                let units = world.units_mut();
                let Some(airport) = units.get(id) else {
                    return false;
                };
                let exiting = airport.complex.mExitingUnitID;
                if airport.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT || exiting == -1 {
                    return false;
                }
                if passenger(units, airport, i64::from(exiting as u32)).map_or(0, |(_, handle)| handle) != plane {
                    return false;
                }
                units.get_mut(id).expect("live airport").complex.mExitingUnitID = -1;
                return true;
            }
            Self::UnloadCargo { cargo, index } => {
                let keep = retained(cargo);
                let weight = Query::Class(ClassField::Weight).get(world, cargo) as i32;
                if let Some(unit) = world.units_mut().get_mut(id) {
                    let cx = &mut unit.complex;
                    cx.mCargo.remove(index);
                    cx.mCargoRoom = cx.mCargoRoom.wrapping_add(weight);
                }
                return keep;
            }
            Self::RestoreBehavior | Self::ResetLinks { .. } => {
                let Some(unit) = world.units().get(id) else {
                    return false;
                };
                let class = unit.unit.mUnitClass.and_then(|id| world.class(id)).and_then(|cls| cls.links.mBehavior);
                let available = |id: &crate::ids::BehaviorId| {
                    crate::world::unit_fields::behavior_id_from_index(id.index()).is_some()
                };
                let behavior = if let Self::ResetLinks { has_class } = self {
                    crate::units::cu_life::reset_behavior(has_class, class, available)
                } else {
                    let human = Query::IsHuman.get(world, handle) != 0;
                    crate::units::cu_life::inherited_behavior(unit.complex.mBehavior, human, class, available)
                };
                let Some(unit) = world.units_mut().get_mut(id) else {
                    return false;
                };
                unit.complex.mBehavior = behavior;
                if matches!(self, Self::ResetLinks { .. }) {
                    crate::units::cu_life::reset_links(&mut unit.complex);
                }
            }
            Self::InitializeClass(handle) => {
                let class = if handle == 0 {
                    world.units().get(id).and_then(|u| u.unit.mUnitClass).and_then(|id| world.class(id))
                } else {
                    world.unit_classes().by_handle(handle)
                };
                let props = class.map(crate::units::cu_life::InitialProperties::read).unwrap_or_default();
                let Some(unit) = world.units_mut().get_mut(id) else {
                    return false;
                };
                props.install(unit);
            }
            #[cfg(test)]
            Self::HeroesInProduction(value) => {
                if let Some(pid) = world.units().get(id).and_then(|x| x.rts.mPlayer) {
                    if let Some(player) = world.player_mut(pid) {
                        player.fields.mNumHeroesInProduction = value;
                    }
                }
            }
            Self::Link(field, target) => {
                let link = rec::unit_id_in(world, target);
                let Some(x) = world.units_mut().get_mut(id) else { return false };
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
                    Link::HoldByGrowth => {
                        // A held unit can refer back to the holder. Detach the
                        // list to allow shared access to every growth value.
                        let mut held = std::mem::take(&mut cx.mHeldUnits);
                        held.push(link);
                        let growth = |item: Option<crate::ids::UnitId>| {
                            item.and_then(|i| world.units().get(i)).map_or(0.0, |u| u.complex.mGrowth)
                        };
                        crate::units::msvc_sort::sort_by(&mut held, |x, y| growth(*x) < growth(*y));
                        world.units_mut().get_mut(id).expect("holder remains live during sort").complex.mHeldUnits =
                            held;
                    }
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
            Self::PatrolGroup(_) => unreachable!(),
            Self::Field(field) => {
                if let Some(record) = world.units_mut().get_mut(id) {
                    return field.apply(record);
                }
            }
        }
        false
    }
}

impl Field {
    fn apply(self, record: &mut crate::world::Unit) -> bool {
        let cx = &mut record.complex;
        match self {
            Self::Sound(value) => cx.mSound = value,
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
            Self::ClearCloakedTime => cx.mCloaked = 0,
            Self::ClearCloakable => cx.mIsCloakable = false,
            Self::ClearCloaked => cx.mIsCloaked = false,
            Self::ReplaceAffecting(kept) => cx.mAffectingAreaEffects = kept,
            Self::ResetEffectCount => cx.mNumAreaEffects = 0,
            Self::CountEffect => cx.mNumAreaEffects = cx.mNumAreaEffects.wrapping_add(1),
            Self::ClearGarrison => crate::units::u12a_small::clear_garrison(cx),
            Self::ClearCollision => crate::units::u12a_small::clear_collision_state(cx),
            #[cfg(test)]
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
            Self::Disabled(value) => cx.mIsDisabled = value,
            Self::DisabledReason(value) => cx.mDisabledReason = value,
            Self::CamouflageTimer(value) => cx.mCamouflageTimer = value,
            Self::U32C(value) => cx.mU32C = value,
            Self::Growth(value) => cx.mGrowth = value,
            Self::CollisionRadius(value) => cx.mCollisionRadius = value,
            Self::Tinted(value) => cx.mIsTinted = value,
            Self::Built(value) => cx.mIsBuilt = value,
            Self::Paid => cx.mIsPaidFor = true,
            Self::NewTurrets(value) => cx.mTurretAngles = vec![0.0; value],
            Self::ResetTurret(value) => cx.mTurretAngles[value] = 0.0,
            Self::RemoveHeld(value) => {
                cx.mHeldUnits.remove(value);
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
            Self::RemoveContact(value) => return record.remove_contact(value),
        }
        false
    }
}

#[cfg(test)]
mod recording {
    use super::*;
    /// Recorder keys are confined to the mock hosts. Indexed records log the
    /// index as a separate argument so a test can queue answers for each slot.
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
    pub enum Trace {
        SetPlacedModel,
        DereferenceSound,
        ReferenceSound,
        StopSound,
        PlayFrameSound,
        ClearModel,
        AreaEffectRadius,
        AffectingRemovedFrom,
        AffectingChecksum,
        AreaEffectChecksum,
        DestroyHealEffect,
        DestroyFireEffect,
        DestroyConversionEffect,
        UnitStatsReset,
        UnitStatsLower,
        TakeOverLoad,
        CreateRemainsUnit,
        IgnoreTarget,
        TargetIgnored,
        CaptureIgnored,
        CanGetTo,
        TileContinentNonSpace,
        ContinentId,
        WaitingGatherer,
        QueuePushGoal,
        GoalSetQueueOwner,
        QueueGoal,
        NextWaypointPoint,
        SetGoal,
        FleeGoal,
        NewLocationGoal,
        GroundTarget,
        GoalReplace,
        GoalChecksum,
        MoveSightCircle,
        ShowOnMinimap,
        SetGathering,
        UnloadButtons,
        LoadButtons,
        PartLoadButtons,
        SetAnimationModel,
        SetPartModel,
        ModelSound1,
        ModelSound2,
        SetFoundationModel,
        SetGraphicModel,
        AddGeneratedEffect,
        ClearAffecting,
        ClearGenerated,
        CopyLocation,
        InitializeCollision,
        ResetLocation,
        SetColor,
        SetHeightAtPoint,
        SetModelFrame,
        SetModelScale,
        SetModelXY,
        SetModelXYZ,
        SetTileScale,
        StartFanaticism,

        ApplyOf,
        ApplyTransformation,
        EffectTop,
        GroundPoint,
        LocationOut,
        PositionOf,
        SetLocation,
        TerrainPitch,
        TerrainRoll,
        TopPointOf,

        SetCommand,
        UnitSetPlanet,
        SetNextFrame,
        KeepMapPosition,
        LandContinent,
        ApplyCommand,
        RefundTechnology,
        PartUnitCompleted,
        PlayerViews,
        PlayerSelectedViews,
        PlayerUpdateSelection,
        PlayerClearSelectedViewed,
        SetOffMapReason,
        FliesOver,
        ClassIsAircraft,
        TransportDomains,
        TransportUnloadRange,
        TCaptureInReach,
        SCaptureCanReach,
        SCaptureBordering,
        SightOn,
        SightOff,
        KillPart,
        KillUnit,
        UnitKill,
        UnitRemove,
        UnitLoadMedia,
        RemoveCloakEffect,
        RandomPointAhead,
        PartSetAway,
        InReachOf,
        GetPosition,
        DistanceSquaredToTile,
        UnitContainerDereference,
        HolderRelease,
        UnitInit,
        UnitChecksum,
        SoundParameters,
        HasSwimAnimation,
        IsSwimming,
        FanaticismPeriod,
        FanaticismParam,
        WorldCanReach,
        WorldBordering,
        QueueUncaptured,
        KeepStrongest,
        ReleaseContainer,
        HeldClearHolder,
        HeldDereference,
        BuildTargetDereference,
        CitizenFrontDereference,
        CargoDereferenceAt,
        FirstQueueLen,
        QueueFrontGoal,
        QueueGoalCount,
        UnitGoalCount,
        QueueGoalAt,
        UnitGoalAt,
        GoalChanged,
        StatsAreaTemplate,
        ModelStartFrame,
        ModelLastFrame,
        ModelSound1Frame,
        ModelSound2Frame,
        GraphicStartFrame,
        GraphicFrameCount,
        GraphicLastFrame,
        RefundTotal,
        Resource,
        SetRefundTotal,
        AddContact,
        ReplaceCargoWithThis,
        UnitStartAction,
        PartAtcAddAirport,
        CargoAdded,
        CargoRemoved,
        CargoUnloaded,
        MapTile,
        CanStandOn,
        MoveToTile,
        MoveToUpdate,
        TileDestination,
        MoveToLocation,
        CommandType,
        ScriptAction,
        UnitTile,
        GoalQueueCount,
        HoldPeer,
        CreateDeathUnit,
        StartAction,
        PlayEffect,
        ClearGoals,
        UpdateJit,
        KillCargo,
        CancelQueuedProduction,
        ReleaseFireEffect,
        ReleaseConversionEffect,
        UpdateCamouflage,
        UpdateCamouflageCommand,
        LinkPartTo,
        AddBuildTargetUnit,
        ReleaseCargo,
        TakeOffMap,
        SetAnimationState,
        UpdateWaterStateOff,
        SetHitPoints,
        ClearGatheredResource,
        ClearGoalQueue,
        PayInsurance,
        CopyAnimation,
        ClearHolder,
        SetOwner,
        ReleaseHealEffect,
        ReleaseSound,
        CopySound,
        SetAnimationFrame,
        CopyAnimationFrame,
        PatrolRemove,
        PatrolDereference,
        ReferenceOther,
        ClearReferences,
        ResetComplex,
        FreeNode,
        ResetRts,
        GeneratedCount,
        ResetUnit,
        ActionChanged,
        UnitActionChanged,
        UnitCopyFrom,
        HasCamouflage,
        CamouflageSet,
        AtcRemoveAirport,
        AtcRemoveCargo,
        AtcAddAirport,
        AtcClearAirportQueue,
        ApproachAttach,
        ModelFrame,
        UnitPlayer,
        HasPlayer,
        LocationX,
        LocationY,
        GoalKindOf,
        GoalIsBuild,
        RestoreBehavior,
        ResetLinks,
        InReach,
        PatrolReference,
        CloakedEnemy,
        NotCurrentPlayer,
        CurrentPlayerHandle,
        DropPath,
        DropFinishedGoals,
        IsTransport,
        IsAirBase,
        TileTerrain,
        TileLevel,
        ComplexUnit,
        GameTime,
        UnitGoalQueueCount,
        QueuedGoal,
        RefreshGoals,
        RefreshActiveGoal,
        UnitTaken,
        UpdateFreeUnitPower,
        CanProduce,
        Pay,
        CanAfford,
        HeroCount,
        PartOwner,
        OffMapInfo,
        ActiveGroupHas,
        Deselect,
        IsLandBuilding,
        PartIsLandBuilding,
        AffectingCount,
        ScenarioGame,
        Random,
        TransportClass,
        TransportHasRoom,
        DisbandEffect,
        TeleportInEffect,
        ReferenceUnit,
        UnloadCargo,
        SightOnHere,
        PartSightOff,
        PartSightOn,
        OtherIsFoundation,
        AddDeadStatistic,
        UnitDeadStatistic,
        Dereference,
        UnitFreeNode,
        ShuttingDown,
        FloorCoordinate,
        FloatToLong,
        InsuranceSound,
        PlayAtVolume,
        Model,
        EffectDereference,
        Activate,
        ActivateUnit,
        DeactivateUnit,
        DeactivateThis,
        SwapKind,
        HasInsurance,
        HasParatroopers,
        CamouflageTiming2,
        CamouflageTiming,
        ResetStatistics,
        LowerStatistics,
        PostProductionUpdate,
        PostUnloadTechnology,
        PostLoadTechnology,
        ContinentCategory,
        ContinentById,
        FanaticismCost,
        ReloadRange,
        UnloadFailedText,
        CaptureIgnore,
        ContinentNonSpace,
        ContinentAt,
        MapSize,
        IsSpaceMap,
        AddEvent,
        GoalQueueClear,
        QueuePopFrontGoal,
        WaypointCount,
        CopyWaypoints,
        AttackGoalOf,
        AttackTargetIsThis,
        GroundGoalOf,
        BuildGoalTarget,
        GatherGoal,
        FindGatherSpot,
        SetUnloadTransport,
        GoalClone,
        GoalSuits,
        GoalStart,
        AbandonGoal,
        QueueAbandonFront,
        SightReady,
        FreeCamera,
        CreateAreaEffect,
        UnitModelParts,
        GraphicNumParts,
        ScratchTilesShuffle,
        SInsuranceChatLine,
        TPmSetLocation,
        UnitSetTransformation,
        BallisticPitch,
        LineBlocked,
        UnloadCargoAt,
        UnloadCargoAtIndex,
        LineFromBlocked,
        ScratchRingCorners,
        ScratchSquareRing,
        GetInsurance,
        ResearchNode,
        ClassTechNode,
        CurrentNode,
        UnloadResearchMedia,
        CitizenTechHasType,
        NodeAvailable,
        NodeMakesUnit,
        NodeUnitClass,
        NodeBuildTime,
        SetNodeAllowed,
        NodeAllowed,
        NodeKind,
        UnitUpgrade,
        BuildTimeScale,
        UpgradeAreaTemplate,
        Read(Query),
        ReadFloat(FloatField),
        PeerFloat(FloatField),
        Peer(Query),
        Link(Link),
        PeerLink(Link),
        PreviousNext,
        InitializeClass,
        MoveCoordinates,
        ReleaseExiting,
        RestartSearch,
        HeroesInProduction,
        Stop,
        SetSound,
        SetPatrolGroup,
        SetTimeWarp,
        SetClearHeal,
        SetClearConversion,
        SetClearFire,
        SetInvalidate,
        SetClearGoal,
        SetClearActiveGoal,
        SetClearAnimationTime,
        SetClearShiftQueued,
        SetClearTurrets,
        SetClearCloakedTime,
        SetClearCloakable,
        SetClearCloaked,
        SetReplaceAffecting,
        SetResetEffectCount,
        SetCountEffect,
        SetClearGarrison,
        SetClearCollision,
        SetClearHeld,
        SetClearBuildTargets,
        SetClearIgnored,
        SetClearQueue,
        SetPopQueue,
        SetResearch,
        SetFoundation,
        SetProductionTime,
        SetAnimation,
        SetPauseAnimation,
        SetCargoRoom,
        SetGarrisonCount,
        SetGarrisonPopulation,
        SetWaterState,
        SetDisabled,
        SetDisabledReason,
        SetCamouflageTimer,
        SetU32C,
        SetGrowth,
        SetCollisionRadius,
        SetReloadTimer,
        SetTinted,
        SetBuilt,
        SetPaid,
        SetNewTurrets,
        SetResetTurret,
        SetRemoveHeld,
        SetRemoveTarget,
        SetRemoveProduction,
        SetPrependProduction,
        SetAppendProduction,
        SetQueueTechnology,
        SetAddContact,
        SetRemoveContact,
    }
    impl Trace {
        /// Operations on an explicit graphic, player, peer or tile do not receive the caller's unit.
        pub(in crate::units) fn subject(self, caller: u64) -> u64 {
            match self {
                Self::ContinentId
                | Self::GroundTarget
                | Self::ModelSound1
                | Self::ModelSound2
                | Self::NewLocationGoal
                | Self::PartLoadButtons
                | Self::TileContinentNonSpace
                | Self::UnitStatsLower
                | Self::UnitStatsReset
                | Self::ClearGenerated
                | Self::ClearAffecting
                | Self::FanaticismParam
                | Self::FanaticismPeriod
                | Self::KillPart
                | Self::KillUnit
                | Self::LandContinent
                | Self::KeepMapPosition
                | Self::PartSetAway
                | Self::PartUnitCompleted
                | Self::PlayerClearSelectedViewed
                | Self::PlayerSelectedViews
                | Self::PlayerUpdateSelection
                | Self::PlayerViews
                | Self::SetOffMapReason
                | Self::UnitChecksum
                | Self::UnitContainerDereference
                | Self::UnitSetPlanet
                | Self::UnitGoalCount
                | Self::UnitGoalAt
                | Self::ModelStartFrame
                | Self::ModelLastFrame
                | Self::ModelSound1Frame
                | Self::ModelSound2Frame
                | Self::GraphicStartFrame
                | Self::GraphicFrameCount
                | Self::GraphicLastFrame
                | Self::RefundTotal
                | Self::Resource
                | Self::SetRefundTotal
                | Self::AddContact
                | Self::UnitStartAction
                | Self::PartAtcAddAirport
                | Self::MapTile
                | Self::TileDestination => 0,
                _ => caller,
            }
        }
    }
    impl Query {
        pub(in crate::units) fn trace(self, peer: Option<u64>) -> (Trace, u64, i64) {
            let mut a = peer.unwrap_or(0);
            let mut b = 0;
            let key = match self {
                Query::UnitSet(index) => {
                    b = i64::from(index);
                    Query::UnitSet(0)
                }
                Query::InUnitSet(index) => {
                    b = i64::from(index);
                    Query::InUnitSet(0)
                }
                Query::SetHasType(handle) => {
                    a = handle;
                    Query::SetHasType(0)
                }
                Query::PlayerAt(slot) => {
                    b = i64::from(slot);
                    Query::PlayerAt(0)
                }
                Query::BuildQueueIndex(target) => {
                    a = target;
                    Query::BuildQueueIndex(0)
                }
                Query::ComplexLocation(axis) => {
                    b = axis as i64;
                    Query::ComplexLocation(0)
                }
                Query::SelectedClass(handle, field) => {
                    a = handle;
                    Query::SelectedClass(0, field)
                }
                Query::AtcCargoRoom(handle) => {
                    a = handle;
                    Query::AtcCargoRoom(0)
                }
                Query::LookupClass(index) => {
                    b = i64::from(index);
                    Query::LookupClass(0)
                }
                Query::Stance(value) => {
                    a = value;
                    Query::Stance(0)
                }
                Query::EnemyState(value) => {
                    a = value;
                    Query::EnemyState(0)
                }
                Query::StanceToward(value) => {
                    a = value;
                    Query::StanceToward(0)
                }
                Query::Hostile(value) => {
                    a = value;
                    Query::Hostile(0)
                }
                Query::Friend(value) => {
                    a = value;
                    Query::Friend(0)
                }
                Query::TownAt(value) => {
                    b = value as i64;
                    Query::TownAt(0)
                }
                Query::SamePlayer(value) => {
                    a = value;
                    Query::SamePlayer(0)
                }
                Query::SameType(value) => {
                    a = value;
                    Query::SameType(0)
                }
                Query::SameTileSize(value) => {
                    a = value;
                    Query::SameTileSize(0)
                }
                Query::Technology(value) => {
                    b = value as i64;
                    Query::Technology(0)
                }
                Query::Cargo(value) => {
                    b = value as i64;
                    Query::Cargo(0)
                }
                Query::Passenger(value) => {
                    b = value;
                    Query::Passenger(0)
                }
                Query::PassengerIndex(value) => {
                    b = value;
                    Query::PassengerIndex(0)
                }
                Query::BuildTarget(value) => {
                    b = value as i64;
                    Query::BuildTarget(0)
                }
                Query::HeldByUnit(value) => {
                    b = value as i64;
                    Query::HeldByUnit(0)
                }
                Query::ContactMissing(value) => {
                    a = value;
                    Query::ContactMissing(0)
                }
                Query::FindHeld(value) => {
                    a = value;
                    Query::FindHeld(0)
                }
                _ => self,
            };
            (if peer.is_some() { Trace::Peer(key) } else { Trace::Read(key) }, a, b)
        }
    }
    impl Change {
        pub(in crate::units) fn trace(self, peer: Option<u64>) -> (Trace, u64, i64, i64) {
            let (key, a, b, c) = match self {
                Self::UnloadCargo { cargo, index } => (Trace::UnloadCargo, cargo, index as i64, 0),
                Self::RestoreBehavior => (Trace::RestoreBehavior, 0, 0, 0),
                Self::ResetLinks { has_class } => (Trace::ResetLinks, 0, i64::from(has_class), 0),
                Self::ReleaseExiting(plane) => (Trace::ReleaseExiting, plane, 0, 0),
                Self::RestartSearch => (Trace::RestartSearch, 0, 0, 0),
                Self::ReloadTimer { timer, .. } => (Trace::SetReloadTimer, 0, i64::from(timer), 0),
                Self::MoveCoordinates((x, y)) => (Trace::MoveCoordinates, 0, x, y),
                Self::InitializeClass(class) => (Trace::InitializeClass, class, 0, 0),
                Self::HeroesInProduction(x) => (Trace::HeroesInProduction, 0, i64::from(x), 0),
                Self::PreviousNext(x) => (Trace::PreviousNext, 0, i64::from(x), 0),
                Self::Stop => (Trace::Stop, 0, 0, 0),
                Self::Link(Link::CargoAt(index), value) => (Trace::Link(Link::CargoAt(0)), value, index as i64, 0),
                Self::Link(key, value) => {
                    (if peer.is_some() { Trace::PeerLink(key) } else { Trace::Link(key) }, value, 0, 0)
                }
                Self::PatrolGroup(x) => (Trace::SetPatrolGroup, x, 0, 0),
                Self::Field(field) => match field {
                    Field::Sound(x) => (Trace::SetSound, SoundInstanceHandle::opt_raw(x) as u64, 0, 0),
                    Field::TimeWarp => (Trace::SetTimeWarp, 0, 0, 0),
                    Field::ClearHeal => (Trace::SetClearHeal, 0, 0, 0),
                    Field::ClearConversion => (Trace::SetClearConversion, 0, 0, 0),
                    Field::ClearFire => (Trace::SetClearFire, 0, 0, 0),
                    Field::Invalidate => (Trace::SetInvalidate, 0, 0, 0),
                    Field::ClearGoal => (Trace::SetClearGoal, 0, 0, 0),
                    Field::ClearActiveGoal => (Trace::SetClearActiveGoal, 0, 0, 0),
                    Field::ClearAnimationTime => (Trace::SetClearAnimationTime, 0, 0, 0),
                    Field::ClearShiftQueued => (Trace::SetClearShiftQueued, 0, 0, 0),
                    Field::ClearTurrets => (Trace::SetClearTurrets, 0, 0, 0),
                    Field::ClearCloakedTime => (Trace::SetClearCloakedTime, 0, 0, 0),
                    Field::ClearCloakable => (Trace::SetClearCloakable, 0, 0, 0),
                    Field::ClearCloaked => (Trace::SetClearCloaked, 0, 0, 0),
                    Field::ReplaceAffecting(_) => (Trace::SetReplaceAffecting, 0, 0, 0),
                    Field::ResetEffectCount => (Trace::SetResetEffectCount, 0, 0, 0),
                    Field::CountEffect => (Trace::SetCountEffect, 0, 0, 0),
                    Field::ClearGarrison => (Trace::SetClearGarrison, 0, 0, 0),
                    Field::ClearCollision => (Trace::SetClearCollision, 0, 0, 0),
                    Field::ClearHeld => (Trace::SetClearHeld, 0, 0, 0),
                    Field::ClearBuildTargets => (Trace::SetClearBuildTargets, 0, 0, 0),
                    Field::ClearIgnored => (Trace::SetClearIgnored, 0, 0, 0),
                    Field::ClearQueue => (Trace::SetClearQueue, 0, 0, 0),
                    Field::PopQueue => (Trace::SetPopQueue, 0, 0, 0),
                    Field::Research(x) => (Trace::SetResearch, 0, i64::from(x), 0),
                    Field::Foundation(x) => (Trace::SetFoundation, 0, i64::from(x), 0),
                    Field::ProductionTime(x) => (Trace::SetProductionTime, 0, i64::from(x), 0),
                    Field::Animation(x) => (Trace::SetAnimation, 0, i64::from(x), 0),
                    Field::PauseAnimation(x) => (Trace::SetPauseAnimation, 0, i64::from(x), 0),
                    Field::CargoRoom(x) => (Trace::SetCargoRoom, 0, i64::from(x), 0),
                    Field::GarrisonCount(x) => (Trace::SetGarrisonCount, 0, i64::from(x), 0),
                    Field::GarrisonPopulation(x) => (Trace::SetGarrisonPopulation, 0, i64::from(x), 0),
                    Field::WaterState(x) => (Trace::SetWaterState, 0, i64::from(x), 0),
                    Field::Disabled(x) => (Trace::SetDisabled, 0, i64::from(x), 0),
                    Field::DisabledReason(x) => (Trace::SetDisabledReason, 0, i64::from(x), 0),
                    Field::CamouflageTimer(x) => (Trace::SetCamouflageTimer, 0, i64::from(x), 0),
                    Field::U32C(x) => (Trace::SetU32C, 0, i64::from(x), 0),
                    Field::Growth(x) => (Trace::SetGrowth, 0, i64::from(x.to_bits()), 0),
                    Field::CollisionRadius(x) => (Trace::SetCollisionRadius, 0, i64::from(x.to_bits()), 0),
                    Field::Tinted(x) => (Trace::SetTinted, 0, i64::from(x), 0),
                    Field::Built(x) => (Trace::SetBuilt, 0, i64::from(x), 0),
                    Field::Paid => (Trace::SetPaid, 0, 0, 0),
                    Field::NewTurrets(x) => (Trace::SetNewTurrets, 0, x as i64, 0),
                    Field::ResetTurret(x) => (Trace::SetResetTurret, 0, x as i64, 0),
                    Field::RemoveHeld(x) => (Trace::SetRemoveHeld, 0, x as i64, 0),
                    Field::RemoveTarget(x) => (Trace::SetRemoveTarget, 0, x as i64, 0),
                    Field::RemoveProduction(x) => (Trace::SetRemoveProduction, 0, x as i64, 0),
                    Field::PrependProduction(x) => {
                        (Trace::SetPrependProduction, 0, i64::from(x.mTechnology), i64::from(x.mFlag))
                    }
                    Field::AppendProduction(x) => {
                        (Trace::SetAppendProduction, 0, i64::from(x.mTechnology), i64::from(x.mFlag))
                    }
                    Field::QueueTechnology(x, y) => (Trace::SetQueueTechnology, 0, x as i64, i64::from(y)),
                    Field::AddContact(x) => (Trace::SetAddContact, x, 0, 0),
                    Field::RemoveContact(x) => (Trace::SetRemoveContact, x, 0, 0),
                },
            };
            (key, peer.unwrap_or(a), b, c)
        }
    }
}
#[cfg(test)]
pub use recording::Trace;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Unit, UnitClassUpgrade};

    #[test]
    fn cargo_checks_the_passenger_then_classifies_the_carrier() {
        let mut reads = Vec::new();
        let kind = DeathSwap(Some(71)).recorded(None, |key, unit, arg| {
            reads.push((key, unit, arg));
            if key == Trace::SwapKind {
                5
            } else {
                0
            }
        });
        assert_eq!(kind, Some(5));
        assert_eq!(reads, [Query::PreviousPart.trace(Some(71)), (Trace::ShuttingDown, 0, 0), (Trace::SwapKind, 0, 0),]);
        let mut unit_reads = Vec::new();
        assert_eq!(
            DeathSwap(None).recorded(None, |key, unit, arg| {
                unit_reads.push((key, unit, arg));
                1
            }),
            None
        );
        assert_eq!(unit_reads, [Query::PreviousPart.trace(None)]);
    }

    #[test]
    fn removing_a_contact_reports_only_the_first_release() {
        let mut world = World::new();
        let (_, source) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let (_, peer) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        Change::Field(Field::AddContact(peer)).apply(&mut world, source);
        let remove = || Change::Field(Field::RemoveContact(peer));
        assert!(!remove().apply(&mut world, 0));
        assert!(remove().apply(&mut world, source));
        assert!(!remove().apply(&mut world, source));
    }

    #[test]
    fn passenger_lookup_and_clearance_use_the_first_matching_unsigned_id() {
        let mut world = World::new();
        let mut passenger = Box::new(Unit::new(true));
        passenger.rts.mUnitID = u32::MAX - 1;
        let (pid, plane) = world.units_mut().insert(passenger, true);
        let mut other = Box::new(Unit::new(true));
        other.rts.mUnitID = u32::MAX - 1;
        let (other_id, other) = world.units_mut().insert(other, true);
        let mut airport = Box::new(Unit::new(true));
        airport.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        airport.complex.mCargo = vec![None, Some(pid), Some(other_id)];
        airport.complex.mExitingUnitID = -2;
        let (id, carrier) = world.units_mut().insert(airport, true);
        assert_eq!(Query::PassengerIndex(0).get(&world, carrier), 0);
        assert_eq!(Query::PassengerIndex(-2).get(&world, carrier), -1);
        let saved = i64::from(u32::MAX - 1);
        assert_eq!(Query::PassengerIndex(saved).get(&world, carrier), 1);
        assert_eq!(Query::Passenger(saved).get(&world, carrier) as u64, plane);
        assert!(!Change::ReleaseExiting(other).apply(&mut world, carrier));
        assert_eq!(world.units().get(id).unwrap().complex.mExitingUnitID, -2);
        assert!(Change::ReleaseExiting(plane).apply(&mut world, carrier));
        assert_eq!(world.units().get(id).unwrap().complex.mExitingUnitID, -1);
    }

    #[test]
    fn unload_credits_live_weight_and_checks_holders_before_release() {
        let mut w = World::new();
        let class = crate::ids::ClassId::new(1);
        let mut item = crate::world::UnitClass::new();
        item.fields.mWeight = 2;
        w.unit_classes_mut().insert(class, item);
        let mut cargo = Box::new(Unit::new(true));
        cargo.unit.mUnitClass = Some(class);
        let (pid, peer) = w.units_mut().insert(cargo, true);
        let mut transport = Box::new(Unit::new(true));
        transport.complex.mCargoRoom = 1;
        transport.complex.mCargo = vec![Some(pid), None, Some(pid)];
        let (id, holder) = w.units_mut().insert(transport, true);
        let unload = |index| Change::UnloadCargo { cargo: peer, index };
        w.units_mut().set_holders(pid, 2);
        assert!(unload(2).apply(&mut w, holder));
        let cx = &w.units().get(id).unwrap().complex;
        assert_eq!(cx.mCargo, [Some(pid), None]);
        assert_eq!(cx.mCargoRoom, 3);
        w.units_mut().set_holders(pid, 1);
        w.units_mut().get_mut(id).unwrap().complex.mCargoRoom = i32::MAX;
        assert!(!unload(0).apply(&mut w, holder));
        let cx = &w.units().get(id).unwrap().complex;
        assert_eq!(cx.mCargo, [None]);
        assert_eq!(cx.mCargoRoom, i32::MIN + 1);
    }

    #[test]
    fn hidden_check_sees_new_coordinates_without_replacing_the_old_tile() {
        let mut w = World::new();
        let class = crate::ids::ClassId::new(1);
        let mut item = crate::world::UnitClass::new();
        item.fields.mIsObstacle = true;
        item.fields.mIsProjectile = false;
        item.fields.mDomains = 0;
        item.fields.mMaxVelocity = 0.;
        w.unit_classes_mut().insert(class, item);
        let mut u = Box::new(Unit::new(true));
        u.unit.mUnitClass = Some(class);
        let old = crate::ids::TilePos::new(4, 5);
        u.rts.mTile = Some(old);
        let (id, handle) = w.units_mut().insert(u, true);
        assert!(Change::MoveCoordinates((9, 8)).apply(&mut w, handle));
        let u = w.units().get(id).unwrap();
        assert_eq!((u.rts.mTileX, u.rts.mTileY, u.rts.mTile), (9, 8, Some(old)));
        assert!(!Change::MoveCoordinates((crate::units::eu_body::OFF_MAP, 0)).apply(&mut w, handle));
    }

    #[test]
    fn selection_follows_the_complex_member_and_the_live_group_generation() {
        let mut w = World::new();
        let pid = crate::ids::PlayerId::new(1).unwrap();
        let mut p = Box::new(Player::new());
        let (cid, member) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let group = w.groups_mut().alloc(Default::default());
        w.groups_mut().get_mut(group).unwrap().units.push(member);
        p.objects.mSelectedGroup = crate::units::player_objects::SelectedGroupHandle::from_raw(group.to_raw() as usize);
        w.set_player(pid, p);
        let mut source = Box::new(Unit::new(true));
        source.rts.mPlayer = Some(pid);
        source.unit.mComplexUnit = Some(cid);
        let (_, handle) = w.units_mut().insert(source, true);
        assert_eq!(Query::Selected.get(&w, handle), 1);
        w.groups_mut().remove(group);
        let replacement = w.groups_mut().alloc(Default::default());
        w.groups_mut().get_mut(replacement).unwrap().units.push(member);
        assert_eq!(Query::Selected.get(&w, handle), 0);
    }

    #[test]
    fn holding_sorts_by_live_growth_including_self_and_missing_links() {
        let mut w = World::new();
        let (id, holder) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let (pid, peer) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        w.units_mut().get_mut(id).unwrap().complex.mGrowth = 3.;
        w.units_mut().get_mut(pid).unwrap().complex.mGrowth = 2.;
        for target in [holder, 0, peer] {
            Change::Link(Link::HoldByGrowth, target).apply(&mut w, holder);
        }
        assert_eq!(w.units().get(id).unwrap().complex.mHeldUnits, [None, Some(pid), Some(id)]);
    }

    #[test]
    fn initializing_a_unit_uses_the_selected_class_and_falls_back_to_its_own_class() {
        let mut world = World::new();
        let id = crate::ids::ClassId::new(1);
        let mut own = crate::world::UnitClass::new();
        own.fields.mScale = 1.5;
        own.fields.mIsDeletable = true;
        world.unit_classes_mut().insert(id, own);
        let mut other = crate::world::UnitClass::new();
        other.fields.mScale = 2.0;
        other.fields.mTransportCapacity = 6;
        other.fields.mInnerCollisionSphere = 2.25;
        other.fields.mCategory = 6;
        other.fields.mIsDeletable = false;
        let selected = world.unit_classes_mut().insert(crate::ids::ClassId::new(2), other);
        let mut unit = Box::new(Unit::new(true));
        unit.unit.mUnitClass = Some(id);
        let (uid, source) = world.units_mut().insert(unit, true);
        Change::InitializeClass(selected).apply(&mut world, source);
        let unit = world.units().get(uid).unwrap();
        assert_eq!(unit.physical_model.scale, 2.0);
        assert!(unit.complex.mIsCitizen);
        assert!(!unit.complex.mIsDeletable);
        assert_eq!((unit.complex.mCargoRoom, unit.complex.mCollisionRadius), (6, 2.25));
        Change::InitializeClass(0).apply(&mut world, source);
        let unit = world.units().get(uid).unwrap();
        assert_eq!(unit.physical_model.scale, 1.5);
        assert!(unit.complex.mIsDeletable);
    }

    #[test]
    fn class_queries_resolve_explicit_handles_without_requiring_a_source_unit() {
        let mut world = World::new();
        let id = crate::ids::ClassId::new(2);
        let mut class = crate::world::UnitClass::new();
        class.fields.mUnitType = u32::MAX;
        class.fields.mWeight = -7;
        let handle = world.unit_classes_mut().insert(id, class);
        assert_eq!(Query::LookupClass(2).get(&world, 0) as u64, handle);
        assert_eq!(Query::LookupClass(-1).get(&world, 0), 0);
        assert_eq!(Query::SelectedClass(handle, ClassField::Weight).get(&world, 0), -7);
        assert_eq!(Query::SelectedClass(0, ClassField::Weight).get(&world, 0), 0);
        let mut unit = Box::new(Unit::new(true));
        unit.unit.mUnitClass = Some(id);
        let (_, source) = world.units_mut().insert(unit, true);
        assert_eq!(Query::SelectedClass(0, ClassField::Weight).get(&world, source), -7);
        assert_eq!(Query::Class(ClassField::UnitType).get(&world, source), -1);
        assert_eq!(Query::Class(ClassField::UnsignedType).get(&world, source), i64::from(u32::MAX));
    }

    #[test]
    fn area_effect_replacement_installs_the_retained_handles() {
        let mut unit = Unit::new(true);
        let mut list = crate::tech::area_effect::EeAreaEffectList::default();
        list.items.push(crate::ids::AreaEffectHandle::from_raw(1).unwrap());
        Field::ReplaceAffecting(list.clone()).apply(&mut unit);
        assert_eq!(unit.complex.mAffectingAreaEffects.items, list.items);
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
        assert_eq!(Query::Stance(b).get(&world, a), 7);
        assert_eq!(Query::StanceToward(pb).get(&world, a), 7);
        assert!(!crate::units::uai_cond::OwnerState::read(&world, a).flags.human);
        assert_eq!(Query::EnemyState(pa).get(&world, b), 7);
        assert_eq!(Query::Hostile(b).get(&world, a), 1);
        assert_eq!(Query::Hostile(a).get(&world, b), 0);
        assert_eq!(Query::Hostile(b).get(&world, b), 0);
        assert_eq!(Query::Friend(pb).get(&world, b), 1);
        assert_eq!(Query::Friend(pb).get(&world, a), 0);
        world.take_player(second);
        assert_eq!(Query::Stance(b).get(&world, a), 0);
        assert_eq!(Query::Friend(pb).get(&world, a), 1);
        assert_eq!(Query::Friend(pa).get(&world, 0), 1);
    }

    #[test]
    fn linked_model_reads_preserve_bits_and_missing_targets() {
        let mut world = World::new();
        let mut linked = Box::new(Unit::new(true));
        linked.physical_model.scale = -0.0;
        linked.physical_model.location.m[2][3] = -22.5;
        let (id, _) = world.units_mut().insert(linked, true);
        let mut record = Box::new(Unit::new(false));
        record.unit.mComplexUnit = Some(id);
        let (_, unit) = world.units_mut().insert(record, false);
        assert_eq!(FloatField::ComplexScale.resolve(&world, unit).to_bits(), (-0.0f32).to_bits());
        assert_eq!(Query::ComplexLocation(2).get(&world, unit), i64::from((-22.5f32).to_bits()));
        world.units_mut().remove(id);
        assert_eq!(FloatField::ComplexScale.resolve(&world, unit), 0.0);
        assert_eq!(Query::ComplexLocation(2).get(&world, unit), 0);
        assert_eq!(Query::BuildQueueIndex(unit).get(&world, 0), -1);
        assert_eq!(Query::PlayerAt(u16::MAX).get(&world, unit), 0);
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
        upgrade.fields.mLineOfSight = 13.;
        upgrade.fields.mInverseMaxVelocity = 0.25;
        upgrade.fields.mConversionResistance = 1.;
        let stats = world.register_upgrade(upgrade);
        let mut record = Box::new(Unit::new(true));
        record.unit.mStats = crate::ids::StatsHandle::from_raw(stats as usize);
        record.complex.mVelocity = 8.0;
        let (id, unit) = world.units_mut().insert(record, true);
        assert_eq!(FloatField::Range.resolve(&world, unit), 9.25);
        assert_eq!(FloatField::LineOfSight.resolve(&world, unit), 13.);
        assert_eq!(FloatField::InverseMaxVelocity.resolve(&world, unit), 0.25);
        assert_eq!(FloatField::ConversionResistance.resolve(&world, unit), 1.);
        Change::Stop.apply(&mut world, unit);
        let cx = &world.units().get(id).unwrap().complex;
        assert_eq!((cx.mVelocity, cx.mF21C), (0.0, 3.5));
        world.remove_upgrade(stats);
        Change::Stop.apply(&mut world, unit);
        assert_eq!(world.units().get(id).unwrap().complex.mF21C, 0.0);
        assert_eq!(FloatField::Range.resolve(&world, unit), 0.0);
        assert_eq!(FloatField::LineOfSight.resolve(&world, unit), 0.);
        assert_eq!(FloatField::InverseMaxVelocity.resolve(&world, unit), 0.);
        assert_eq!(FloatField::ConversionResistance.resolve(&world, unit), 0.);
    }

    #[test]
    fn linked_parts_handle_self_links_and_retired_slots() {
        let mut world = World::new();
        let (_, unit) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let (other_id, other) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        assert_eq!(Query::SamePlayer(other).get(&world, unit), 1);
        Change::Link(Link::PreviousPart, unit).apply(&mut world, unit);
        Change::PreviousNext(true).apply(&mut world, unit);
        assert_eq!(Query::PreviousNext.get(&world, unit) as u64, unit);
        Change::Link(Link::PreviousPart, other).apply(&mut world, unit);
        Change::PreviousNext(true).apply(&mut world, unit);
        assert_eq!(Query::NextPart.get(&world, other) as u64, unit);
        world.units_mut().remove(other_id);
        assert_eq!(Query::PreviousPart.get(&world, unit), 0);
        assert_eq!(Query::PreviousNext.get(&world, unit), 0);
    }

    #[test]
    fn queues_keep_signed_technology_and_normalize_flags() {
        let mut world = World::new();
        let (_, unit) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        Change::Field(Field::AppendProduction(production_entry(22, 0))).apply(&mut world, unit);
        Change::Field(Field::PrependProduction(production_entry(-77, -1))).apply(&mut world, unit);
        assert_eq!(Query::Technology(0).get(&world, unit), -77);
        assert_eq!(Query::FrontFlag.get(&world, unit), 1);
        assert_eq!(Query::BackTech.get(&world, unit), 22);
        Change::Field(Field::QueueTechnology(1, 33)).apply(&mut world, unit);
        assert_eq!(Query::BackTech.get(&world, unit), 33);
        assert_eq!(Query::QueueSize.get(&world, unit), 2);
    }

    #[test]
    fn consecutive_changes_stay_with_the_original_generation() {
        use crate::units::step::UnitStep;
        let mut world = World::new();
        let (id, handle) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let mut step = UnitStep::new(&mut world, handle, false);
        step.change(Change::Field(Field::CargoRoom(7)));
        assert_eq!(step.world.units().get(id).unwrap().complex.mCargoRoom, 7);
        let unit = step.world.units_mut().remove(id).unwrap().unit;
        let (replacement, same_handle) = step.world.units_mut().insert(unit, true);
        assert_eq!(same_handle, handle);
        assert_ne!(replacement, id);
        step.change(Change::Field(Field::CargoRoom(11)));
        assert_eq!(step.world.units().get(replacement).unwrap().complex.mCargoRoom, 7);
    }

    #[test]
    fn final_or_stale_release_never_projects_a_unit() {
        use crate::units::step::UnitStep;
        let mut world = World::new();
        let (id, handle) = world.units_mut().insert(Box::new(Unit::new(false)), false);
        let mut step = UnitStep::new(&mut world, handle, false);
        assert_eq!(step.retain(), Some(id));
        assert_eq!(
            step.release(|u, item| (u.holders(id), item.as_handle())),
            Some(Release::Retained((Some(1), handle)))
        );
        assert_eq!(
            UnitStep::new(&mut world, handle, false).release(|_, _| panic!("final")),
            Some(Release::<()>::Simple)
        );
        world.units_mut().remove(id);
        assert_eq!(UnitStep::new(&mut world, handle, false).release::<()>(|_, _| panic!("stale")), None);
    }
}
