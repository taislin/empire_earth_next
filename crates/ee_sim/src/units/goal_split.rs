//! Resolve compound goal requests in the original statement order.
use crate::units::rust_goal::*;
use ee_base::math::types::Ge3DPoint;

/// `kMovementAir`
const MOVEMENT_AIR: i64 = 1;
/// `kUnitTypeSp15SpaceFighter`
const UNIT_TYPE_SP15_SPACE_FIGHTER: i64 = 0x2f6;
/// `kUnitTypeWallSpace`
const UNIT_TYPE_WALL_SPACE: i64 = 0x2fe;
/// `kTechWallSpace`
const TECH_WALL_SPACE: i64 = 15013;
/// `kSoundWonderClock`
const SOUND_WONDER_CLOCK: i64 = 0x3be;
/// `kActionFindStorage`, `kActionFindNewStorage`
const ACTION_FIND_STORAGE: u32 = 4021;
const ACTION_FIND_NEW_STORAGE: u32 = 4007;
/// `kResourceStone`
const RESOURCE_STONE: u64 = 4;
/// the hunt's action (0x7e0)
const HUNT_ACTION: i64 = 0x7e0;

/// A unit's plain member the splits read (the world views').
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitRead {
    ActiveGroup,
    HitPoints,
    CommandType,
    TileX,
    TileY,
    Id,
}

/// The carrier and destination belong to the same simulation tick. Release
/// both records before depositing, which can change the load and play audio.
#[derive(Clone, Copy)]
pub struct Deposit {
    pub amount: i64,
    pub carried: u64,
    pub accepted: u64,
}

impl Deposit {
    pub(super) fn read(world: &crate::World, unit: u64, container: u64) -> Option<Self> {
        let carrier = world.units().get_by_handle(unit)?;
        let amount = i64::from(carrier.unit.mResourceAmount);
        if amount <= 0 {
            return None;
        }
        let target = world.units().get_by_handle(container)?;
        Some(Self {
            amount,
            carried: u64::from(carrier.unit.mResourceType),
            accepted: u64::from(target.unit.mResourceType),
        })
    }
    fn allowed(&self) -> bool {
        self.amount > 0 && (self.accepted == RESOURCE_ANY || self.carried == self.accepted)
    }
}

/// `kResourceAny`
pub(super) const RESOURCE_ANY: u64 = 1;

#[derive(Clone, Copy, Default)]
pub struct GatherTime {
    pub ticks: i32,
    /// Stone uses raw ticks and never reads the game variant table.
    variant: Option<usize>,
}

impl GatherTime {
    pub(super) fn read(world: &crate::World, unit: u64, resource: u64) -> Self {
        use crate::world::UnitView;
        let target = UnitView::from_world_handle(world, resource).expect("a resource handle");
        let land =
            target.class_in(world).is_some_and(|c| crate::units::cls_dispatch::is_land_building(c.category() as usize));
        let kind = target.resource_type();
        let index = crate::units::uu_reads::resource_index(kind, target.has_tile_node(), land);
        let ticks = UnitView::from_world_handle(world, unit)
            .and_then(|u| u.stats())
            .and_then(|s| s.upgrade().fields.mGatherTimes.get(index as usize).copied())
            .unwrap_or_default();
        Self { ticks, variant: (kind != RESOURCE_STONE).then(|| crate::world::view::game_variant_id(world)) }
    }

    fn scaled(self, scale: impl FnOnce(usize) -> f32) -> i32 {
        self.variant.map_or(self.ticks, |id| ee_base::math::um::lrintf(scale(id) * self.ticks as f32))
    }

    fn work_ticks(self) -> i32 {
        self.scaled(|id| ee_data::tables::game_variant(id).unwrap_or_default().mWorkTimeFactor)
    }
}

use super::audio::Cue;
use super::uc_body::UnitSound;

#[derive(Clone, Copy)]
pub enum GoalSound {
    Spatial(i64),
    Clock,
    Creation,
}

#[cfg(not(test))]
impl crate::units::cu_records::RecordQuery for GoalSound {
    type Value = (Cue, u64);
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let id = match self {
            Self::Spatial(id) => id,
            Self::Clock => SOUND_WONDER_CLOCK,
            Self::Creation => return (super::audio::UnitCue::Creation.resolve(world, unit), 0),
        };
        let class = world
            .units()
            .get_by_handle(unit)
            .and_then(|u| u.unit.mUnitClass)
            .and_then(|id| world.class(id))
            .map_or(0, |c| c.as_handle());
        (Cue::new(world, world.shared.sounds.handle(id as u32) as u64), class)
    }
}

/// Ground units stay on their own continent. Space fighters may always
/// sample another one, even when a terrain restriction would ground a flier.
fn local_continent(domains: i64, space_blocked: bool, kind: impl FnOnce() -> i64) -> bool {
    (domains & MOVEMENT_AIR == 0 || space_blocked) && kind() != UNIT_TYPE_SP15_SPACE_FIGHTER
}

/// What a split asks: the C++ statements (`raw`) and the Rust reads and calls.
pub trait GoalSplitHost {
    #[cfg(not(test))]
    fn continent(&mut self, unit: u64) -> u64;
    #[cfg(test)]
    fn continent(&mut self, a: u64) -> u64 {
        let h = self;
        let domains = op0(h, GoalOp::ClassDomains, a, 0);
        let blocked = domains & MOVEMENT_AIR != 0
            && op0(h, GoalOp::SpaceMap, 0, 0) != 0
            && op_ints(h, GoalOp::CanMoveOnTerrain, a, 0, &[12]) == 0;
        let ground = local_continent(domains, blocked, || op0(h, GoalOp::ClassUnitType, a, 0));
        (if ground { op0(h, GoalOp::ContinentAt, a, 0) } else { op0(h, GoalOp::RandomContinent, 0, 0) }) as u64
    }
    /// Create at the resource position and return the fire slot value.
    #[cfg(not(test))]
    fn beam_effect(&mut self, unit: u64, resource: u64) -> u32;
    #[cfg(test)]
    fn beam_effect(&mut self, _: u64, _: u64) -> u32 {
        panic!("unexpected mining beam")
    }
    #[cfg(not(test))]
    fn calamity_class(&mut self, unit: u64, io: &mut EeUnitsGoalIo) -> i64;
    #[cfg(test)]
    fn calamity_class(&mut self, unit: u64, io: &mut EeUnitsGoalIo) -> i64 {
        let node = op_ints(self, GoalOp::PlayerTech, unit, 0, &[io.i[0]]) as u64;
        if node == 0 {
            return 0;
        }
        io.i[0] = op0(self, GoalOp::NodeCalamity, node, 0);
        self.raw(GoalOp::CalamityClassOf, 0, 0, io)
    }

    #[cfg(not(test))]
    fn goal_sound(&mut self, unit: u64, sound: GoalSound) -> (Cue, u64);
    #[cfg(test)]
    fn goal_sound(&mut self, unit: u64, sound: GoalSound) -> (Cue, u64) {
        let id = match sound {
            GoalSound::Spatial(id) => op_ints(self, GoalOp::SoundGet, 0, 0, &[id]),
            GoalSound::Clock => op_ints(self, GoalOp::SoundGet, 0, 0, &[SOUND_WONDER_CLOCK]),
            GoalSound::Creation => op0(self, GoalOp::CreationSound, unit, 0),
        };
        (Cue::mock(id as u64), 0)
    }
    #[cfg(not(test))]
    fn sound_parameters(&mut self, source: UnitSound) -> [f32; 3];
    #[cfg(test)]
    fn sound_parameters(&mut self, UnitSound { unit, sound, .. }: UnitSound) -> [f32; 3] {
        let mut io = EeUnitsGoalIo::default();
        self.raw(GoalOp::SoundParameters, unit, sound, &mut io);
        [io.f[0], io.f[1], io.f[2]]
    }
    fn play_cue(&mut self, cue: Cue, params: Option<[f32; 3]>) {
        #[cfg(not(test))]
        match params {
            Some(at) => cue.one_shot(at),
            None => cue.play(super::audio::Playback::DefaultVolume),
        }
        #[cfg(test)]
        match params {
            Some(at) => {
                let mut io = EeUnitsGoalIo::default();
                io.f[..3].copy_from_slice(&at);
                self.raw(GoalOp::SoundPlay, cue.handle, 0, &mut io);
            }
            None => {
                op0(self, GoalOp::PlaySample, cue.handle, 0);
            }
        }
    }
    fn clock(&mut self, cue: Cue) {
        #[cfg(not(test))]
        cue.one_shot([1., 0., 1.]);
        #[cfg(test)]
        op0(self, GoalOp::SoundPlayPlain, cue.handle, 0);
    }

    /// one `GoalOp` case
    fn raw(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64;
    /// unit `unit`'s member
    fn read(&mut self, unit: u64, what: UnitRead) -> i64;
    /// `GetPosition`
    fn position(&mut self, unit: u64) -> [f32; 3];
    /// `ee_units_uu_deposit_load(unit, container)` (uu_world.rs)
    fn deposit_load(&mut self, unit: u64, container: u64);
    fn deposit(&mut self, unit: u64, container: u64) -> Option<Deposit>;
    fn gather_time(&mut self, unit: u64, resource: u64) -> i32;
}

fn op0<H: GoalSplitHost + ?Sized>(h: &mut H, op: GoalOp, a: u64, b: u64) -> i64 {
    h.raw(op, a, b, &mut EeUnitsGoalIo::default())
}

fn op_ints<H: GoalSplitHost + ?Sized>(h: &mut H, op: GoalOp, a: u64, b: u64, ints: &[i64]) -> i64 {
    let mut io = EeUnitsGoalIo::default();
    io.i[..ints.len()].copy_from_slice(ints);
    h.raw(op, a, b, &mut io)
}

/// A call over tiles handed in place via `io.i[2k], io.i[2k + 1]`.
fn with_tiles<H: GoalSplitHost + ?Sized>(
    h: &mut H,
    op: GoalOp,
    a: u64,
    b: u64,
    io: &mut EeUnitsGoalIo,
    _n: usize,
) -> i64 {
    h.raw(op, a, b, io)
}

/// `GetSoundParameters` then `Play` of sound `sound` for unit `unit` (nothing for no sound).
fn play_unit_sound<H: GoalSplitHost + ?Sized>(h: &mut H, unit: u64, sound_id: i64) {
    let (cue, class) = h.goal_sound(unit, GoalSound::Spatial(sound_id));
    if cue.handle != 0 {
        let params = h.sound_parameters(UnitSound { class, unit, sound: cue.handle });
        h.play_cue(cue, Some(params));
    }
}

/// Answers the compound operation `op` (`Some`) from its statements, or `None`: `op` is one statement already.
pub fn split<H: GoalSplitHost + ?Sized>(h: &mut H, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> Option<i64> {
    Some(match op {
        GoalOp::StartAction => {
            op_ints(h, GoalOp::BeginAction, a, 0, &[io.i[0]]);
            if io.i[1] == 0 {
                op0(h, GoalOp::ActionChanged, a, 0);
            }
            0
        }
        GoalOp::FindUnit => op0(h, if b != 0 { GoalOp::FindComplex } else { GoalOp::FindPlain }, a, 0),
        GoalOp::TellGroup => {
            if h.read(a, UnitRead::ActiveGroup) != 0 {
                h.raw(GoalOp::NotifyGroup, a, b, io);
            }
            0
        }
        // the cast calamity's
        GoalOp::CalamityClass => h.calamity_class(a, io),
        GoalOp::CreateCalamity => {
            let calamity = io.i[1];
            let source = h.read(a, UnitRead::Id);
            let player = op0(h, GoalOp::UnitPlayerId, io.i[4] as u64, 0);
            match io.i[0] {
                3 => {
                    let target = h.read(b, UnitRead::Id);
                    op_ints(h, GoalOp::CreateUnitCalamity, 0, 0, &[calamity, source, target, player])
                }
                2 => op_ints(h, GoalOp::CreateLocationCalamity, 0, 0, &[calamity, source, io.i[2], io.i[3], player]),
                _ => op_ints(h, GoalOp::CreateGlobalCalamity, 0, 0, &[calamity, source, 0, player]),
            }
        }
        GoalOp::ContactRange => {
            let target = h.position(b);
            let point = h.position(a);
            let p = Ge3DPoint { x: point[0], y: point[1], z: point[2] };
            let distance = p.distance_to_squared(Ge3DPoint { x: target[0], y: target[1], z: target[2] });
            let mut args = EeUnitsGoalIo::default();
            args.f[0] = distance;
            h.raw(GoalOp::InContactRange, a, b, &mut args)
        }
        // the explore goal's
        GoalOp::PathAreaBounds => {
            let area = op0(h, GoalOp::PathAreaAt, a, 0) as u64;
            if area == 0 {
                return Some(0);
            }
            io.i[0] = op0(h, GoalOp::AreaTop, area, 0);
            io.i[1] = op0(h, GoalOp::AreaBottom, area, 0);
            io.i[2] = op0(h, GoalOp::AreaLeft, area, 0);
            io.i[3] = op0(h, GoalOp::AreaRight, area, 0);
            1
        }
        GoalOp::TileScreen => {
            let (x, y) = (io.i[0], io.i[1]);
            let tile = op_ints(h, GoalOp::InteriorTile, 0, 0, &[x, y]) as u64;
            if tile == 0 || op0(h, GoalOp::TileVisible, a, tile) != 0 {
                return Some(1);
            }
            i64::from(
                (op0(h, GoalOp::ClassDomains, a, 0) & MOVEMENT_AIR) != 0
                    && (op0(h, GoalOp::SpaceMap, 0, 0) == 0 || op_ints(h, GoalOp::CanMoveOnTerrain, a, 0, &[12]) != 0),
            )
        }
        GoalOp::ContinentPoint => {
            let area = h.continent(a);
            if area == 0 {
                return Some(0);
            }
            h.raw(GoalOp::AreaRandomPoint, area, 0, io);
            1
        }
        GoalOp::NoticeForeign => {
            let target = op0(h, GoalOp::FindNearbyTarget, a, 0) as u64;
            if target != 0 {
                op0(h, GoalOp::NoticeForeignUnit, a, target);
            }
            0
        }
        // the unload transport's
        GoalOp::CanUnloadAt => {
            if op0(h, GoalOp::IsTransport, a, 0) != 0 {
                op_ints(h, GoalOp::TransportCanUnloadAt, a, 0, &[io.i[0], io.i[1]])
            } else {
                op_ints(h, GoalOp::TileFree, a, 0, &[io.i[0], io.i[1]])
            }
        }
        GoalOp::FindUnloadTiles => {
            let op = if op0(h, GoalOp::IsTransport, a, 0) != 0 {
                GoalOp::TransportUnloadTiles
            } else {
                GoalOp::AirplaneUnloadTiles
            };
            with_tiles(h, op, a, 0, io, 4);
            0
        }
        GoalOp::CanUnloadNear => with_tiles(h, GoalOp::CanUnloadAtPoint, a, 0, io, 3),
        GoalOp::UnloadSound | GoalOp::PlaySound => {
            if op == GoalOp::UnloadSound {
                io.i[0] = if io.i[0] != 0 { op0(h, GoalOp::SpaceUnloadSound, 0, 0) } else { 0x184 };
            }
            play_unit_sound(h, a, io.i[0]);
            0
        }
        // Load goals
        GoalOp::CanLoad => {
            i64::from(op0(h, GoalOp::IsTransport, a, 0) != 0 && op0(h, GoalOp::TransportCanLoad, a, b) != 0)
        }
        GoalOp::Rendezvous => {
            if io.i[4] == 0 {
                with_tiles(h, GoalOp::FindRendezvous, a, 0, io, 2);
            } else {
                // the transport base's rendezvous: its own tile for both
                let (x, y) = (h.read(a, UnitRead::TileX), h.read(a, UnitRead::TileY));
                io.i[..4].copy_from_slice(&[x, y, x, y]);
            }
            0
        }
        GoalOp::GarrisonUpgrade => {
            let node = op_ints(h, GoalOp::TechTreeGet, a, 0, &[io.i[0]]) as u64;
            io.i[0] = i64::from(node != 0);
            if node == 0 {
                return Some(0);
            }
            let upgrade = op0(h, GoalOp::NodeNewClass, node, 0);
            let class = op_ints(h, GoalOp::ClassTable, 0, 0, &[upgrade]) as u64;
            let available = if class != 0 {
                let technology = op0(h, GoalOp::ClassTechnology, class, 0);
                op_ints(h, GoalOp::TechTreeGet, a, 0, &[technology]) as u64
            } else {
                0
            };
            io.i[1] = upgrade;
            io.i[2] = i64::from(available != 0 && op0(h, GoalOp::NodeAvailable, available, 0) != 0);
            0
        }
        GoalOp::Deposit => {
            if h.deposit(a, b).is_some_and(|load| load.allowed()) {
                h.deposit_load(a, b);
            }
            0
        }
        GoalOp::ReplaceClass => {
            let class = op_ints(h, GoalOp::ClassTable, 0, 0, &[io.i[0]]) as u64;
            if class != 0 {
                op0(h, GoalOp::ReplaceUnit, a, class);
            }
            0
        }
        // the build/repair goal's
        GoalOp::NodeInfo => {
            if a != 0 {
                io.i[0] = op0(h, GoalOp::NodeId, a, 0);
                io.i[1] = op0(h, GoalOp::NodeKind, a, 0);
                io.i[2] = op0(h, GoalOp::NodeBuildTime, a, 0);
            }
            0
        }
        GoalOp::CompleteBuilding => {
            // FinishBuilding's completion of an unbuilt building by the worker's player
            let player = op0(h, GoalOp::UnitPlayer, a, 0) as u64;
            if player != 0 && op0(h, GoalOp::PlayerHasTech, player, 0) != 0 {
                op0(h, GoalOp::ResearchClass, player, b);
            }
            op_ints(h, GoalOp::CheckButtons, player, 0, &[io.i[0]]);
            op0(h, GoalOp::SetBuilt, b, 0);
            if op0(h, GoalOp::ClassUnitType, b, 0) == UNIT_TYPE_WALL_SPACE
                && op_ints(h, GoalOp::PlayerTechAvailable, player, 0, &[TECH_WALL_SPACE]) != 0
            {
                op0(h, GoalOp::SpaceWall, b, 0);
            }
            if player == op0(h, GoalOp::CurrentPlayer, 0, 0) as u64 {
                let (cue, _) = h.goal_sound(b, GoalSound::Creation);
                if cue.handle != 0 {
                    h.play_cue(cue, None);
                }
            }
            op0(h, GoalOp::RefreshGroup, 0, 0);
            0
        }
        GoalOp::FillParts => {
            let mut part = op0(h, GoalOp::NextPart, a, 0) as u64;
            while part != 0 {
                op0(h, GoalOp::FullHitPoints, part, 0);
                part = op0(h, GoalOp::NextPart, part, 0) as u64;
            }
            0
        }
        GoalOp::CancelFoundation => {
            // CancelFoundation: the foundation killed, its cost refunded to the worker's player
            let node = io.i[0] as u64;
            op0(h, GoalOp::Kill, a, 0);
            for i in 2..7 {
                let value = op_ints(h, GoalOp::ScaledCost, b, node, &[i]);
                op_ints(h, GoalOp::AddResource, b, 0, &[i, value]);
            }
            0
        }
        GoalOp::BuildEvent => {
            let event = if io.i[0] != 0 { 0x7c42 } else { 0x273a };
            op_ints(h, GoalOp::AddEvent, a, b, &[event]);
            0
        }
        GoalOp::FoundationStarted => {
            // Work's foundation become a building site: the wonder's notice and clock, the media, the parts
            if io.i[0] != 0 {
                if op0(h, GoalOp::UnitPlayer, a, 0) != op0(h, GoalOp::CurrentPlayer, 0, 0) {
                    op0(h, GoalOp::WonderChat, a, b);
                }
                let (cue, _) = h.goal_sound(a, GoalSound::Clock);
                if cue.handle != 0 {
                    h.clock(cue);
                }
            }
            op0(h, GoalOp::LoadClassMedia, a, b);
            op0(h, GoalOp::LoadMedia, a, 0);
            op0(h, GoalOp::PostUnloadClass, a, 0);
            let mut part = op0(h, GoalOp::NextPart, a, 0) as u64;
            while part != 0 {
                op_ints(h, GoalOp::SetHitPoints, part, 0, &[2]);
                op0(h, GoalOp::LoadClassMedia, part, part);
                op0(h, GoalOp::LoadMedia, part, 0);
                op0(h, GoalOp::PostUnloadClass, part, 0);
                op0(h, GoalOp::PartFinished, part, 0);
                part = op0(h, GoalOp::NextPart, part, 0) as u64;
            }
            op0(h, GoalOp::PartFinished, a, 0);
            0
        }
        // the gather goal's
        GoalOp::StorageSearch => {
            // FindStorage's search (an AI may order a settlement for the gatherer instead: the resource manager's
            // BuildSettlementFor only cleared the computer player's selection; main's stage 6)
            let command = h.read(a, UnitRead::CommandType) as u32;
            op0(h, GoalOp::ReleaseFire, a, 0);
            if (command == ACTION_FIND_STORAGE || command == ACTION_FIND_NEW_STORAGE)
                && op0(h, GoalOp::IsHuman, a, 0) == 0
            {
                let cp = op0(h, GoalOp::ComputerPlayer, a, 0) as u64;
                let group = if cp != 0 { op0(h, GoalOp::CpActiveGroup, cp, 0) as u64 } else { 0 };
                if group != 0 && op0(h, GoalOp::GroupNumUnits, group, 0) > 0 {
                    op0(h, GoalOp::GroupClear, group, 0);
                }
            }
            let renew = h.read(a, UnitRead::CommandType) as u32 == ACTION_FIND_NEW_STORAGE;
            op_ints(h, GoalOp::CitizenFindStorage, a, 0, &[i64::from(renew)])
        }
        GoalOp::Hunt => {
            if !(h.read(b, UnitRead::HitPoints) > 0 && op_ints(h, GoalOp::FindAction, a, 0, &[HUNT_ACTION]) != 0) {
                return Some(0);
            }
            op_ints(h, GoalOp::SetAttackGoal, a, b, &[io.i[0]]);
            op_ints(h, GoalOp::BeginAction, a, 0, &[HUNT_ACTION]);
            op0(h, GoalOp::ActionChanged, a, 0);
            1
        }
        // the gathering's (world.rs)
        GoalOp::TakeOne => {
            op0(h, GoalOp::DepleteOne, a, 0);
            op0(h, GoalOp::CreditGatherer, b, a);
            0
        }
        GoalOp::WorkTimer => {
            let rate = h.gather_time(a, b);
            op_ints(h, GoalOp::SetWorkTimer, a, 0, &[i64::from(rate)]);
            0
        }
        _ => return crate::units::goal_more::split_more(h, op, a, b, io),
    })
}

/// The game's: `GoalOp` (the wrapped table) and the world views.
pub struct FfiSplit<'a>(pub &'a EeUnitsGoalHost);

pub(super) struct ScopedFfiSplit<'a> {
    pub host: &'a EeUnitsGoalHost,
    pub owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
}

impl GoalSplitHost for FfiSplit<'_> {
    #[cfg(not(test))]
    fn continent(&mut self, unit: u64) -> u64 {
        ScopedFfiSplit { host: self.0, owner: None }.continent(unit)
    }
    #[cfg(not(test))]
    fn calamity_class(&mut self, unit: u64, io: &mut EeUnitsGoalIo) -> i64 {
        ScopedFfiSplit { host: self.0, owner: None }.calamity_class(unit, io)
    }
    #[cfg(not(test))]
    fn beam_effect(&mut self, unit: u64, resource: u64) -> u32 {
        ScopedFfiSplit { host: self.0, owner: None }.beam_effect(unit, resource)
    }
    #[cfg(not(test))]
    fn goal_sound(&mut self, unit: u64, sound: GoalSound) -> (Cue, u64) {
        ScopedFfiSplit { host: self.0, owner: None }.goal_sound(unit, sound)
    }
    #[cfg(not(test))]
    fn sound_parameters(&mut self, source: UnitSound) -> [f32; 3] {
        ScopedFfiSplit { host: self.0, owner: None }.sound_parameters(source)
    }
    fn raw(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
        ScopedFfiSplit { host: self.0, owner: None }.raw(op, a, b, io)
    }
    fn read(&mut self, unit: u64, what: UnitRead) -> i64 {
        ScopedFfiSplit { host: self.0, owner: None }.read(unit, what)
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        ScopedFfiSplit { host: self.0, owner: None }.position(unit)
    }
    fn deposit_load(&mut self, unit: u64, container: u64) {
        ScopedFfiSplit { host: self.0, owner: None }.deposit_load(unit, container);
    }
    fn deposit(&mut self, unit: u64, container: u64) -> Option<Deposit> {
        ScopedFfiSplit { host: self.0, owner: None }.deposit(unit, container)
    }
    fn gather_time(&mut self, unit: u64, resource: u64) -> i32 {
        ScopedFfiSplit { host: self.0, owner: None }.gather_time(unit, resource)
    }
}

impl GoalSplitHost for ScopedFfiSplit<'_> {
    #[cfg(not(test))]
    fn continent(&mut self, unit: u64) -> u64 {
        use super::cu_records::RecordQuery;
        use super::goal_view::Query;
        // Resolve movement and the manager together. The actual selection can
        // read area records and trace the draw, so run it after the borrow.
        enum Source {
            Tile(i32, i32),
            Random(std::sync::Arc<ee_base::random::RandomStream>),
        }
        let (manager, source) = crate::astar::world_view::with_manager(|world, manager| {
            let value = |q: Query| q.resolve(world, unit).unwrap_or_default();
            let domains = value(Query::Domains);
            let blocked = domains & MOVEMENT_AIR != 0
                && super::rec::MapSource::Published.select(world).is_some_and(|m| m.terrain.is_space_map())
                && value(Query::CanMoveOnTerrain(12)) == 0;
            let ground = local_continent(domains, blocked, || value(Query::UnitType));
            let source = if ground {
                let (_, x, y) = crate::astar::cm_queries::unit_facts_in(world, unit);
                Source::Tile(x, y)
            } else {
                Source::Random(world.shared.random.clone())
            };
            (manager.record().expect("registered continent manager"), source)
        });
        match source {
            Source::Tile(x, y) => manager.continent_at(x, y),
            Source::Random(random) => crate::astar::cm_query::random_continent(manager, 0, &random),
        }
    }

    #[cfg(not(test))]
    fn calamity_class(&mut self, unit: u64, io: &mut EeUnitsGoalIo) -> i64 {
        let Some(super::tech_cases::Caster { index, class, .. }) =
            super::tech_cases::Caster::read(unit, io.i[0] as i32)
        else {
            return 0;
        };
        io.i[0] = i64::from(index);
        let Some(class) = class else {
            return 0;
        };
        io.i[1] = i64::from(crate::tech::calamity_class::ee_calamity_class_target_kind(class.kind));
        io.i[2] = i64::from(class.cost);
        io.i[3] = i64::from(class.range);
        io.i[4] = i64::from(class.kind == crate::tech::calamity_update::kind::VOLCANO);
        io.i[5] = i64::from(class.unit_class);
        class.handle as i64
    }

    #[cfg(not(test))]
    fn beam_effect(&mut self, unit: u64, resource: u64) -> u32 {
        use crate::world::effects::{EffectPlace, EffectRequest};
        let ([x, y, z], catalog, effects) =
            super::unit_geom::geometry_for_owner(self.owner, resource, |world, source| {
                Some((super::unit_geom::position(source), world.shared.graphic_effects.clone(), world.shared.effects))
            })
            .expect("a live unit");
        let graphic_effect =
            catalog.get(crate::game_ids::EEGraphicEffectID::kGraphicEffectSpaceCitizenMiningBeam as u32) as u64;
        effects.create(&EffectRequest {
            graphic_effect,
            place: EffectPlace::UnitToPoint { unit, at: ee_base::math::types::Ge3DPoint { x, y, z }, goal_index: 0 },
        });
        // The original beam request always stored zero, even after successful creation.
        0
    }
    #[cfg(not(test))]
    fn goal_sound(&mut self, unit: u64, sound: GoalSound) -> (Cue, u64) {
        use super::cu_records::RecordQuery;
        sound.live(unit)
    }
    #[cfg(not(test))]
    fn sound_parameters(&mut self, UnitSound { class, unit, sound }: UnitSound) -> [f32; 3] {
        let mut params = [0.; 3];
        let [volume, pan, pitch] = &mut params;
        super::uck_dispatch::game::sound_params(
            [class, unit, sound],
            &mut super::uc_rest::SoundOuts { volume, pan, pitch },
        );
        params
    }

    fn raw(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
        if let Some(v) =
            crate::units::tech_cases::goal_in(self.owner, crate::units::tech_cases::GoalCall { op, a, b, arg: io.i[0] })
        {
            return v;
        }
        #[cfg(not(test))]
        if let Some(v) = crate::units::goal_view::goal_view_in(self.owner, op, a, b, io) {
            return v;
        }
        let request = match op {
            GoalOp::ReplaceUnit => GoalService::ReplaceUnit { unit: a, class: b },
            GoalOp::SetBuilt => GoalService::FinishBuilding { building: a },
            GoalOp::RefreshGroup => GoalService::RefreshGroup,
            GoalOp::WonderChat => GoalService::WonderChat { unit: a, building: b },
            _ => return 0,
        };
        (self.host.op)(request)
    }
    fn read(&mut self, unit: u64, what: UnitRead) -> i64 {
        let project = |u: &crate::world::UnitView<'_>| match what {
            UnitRead::ActiveGroup => u.active_group_handle() as i64,
            UnitRead::HitPoints => u.hit_points(),
            UnitRead::CommandType => i64::from(u.command_type()),
            UnitRead::TileX => u.tile_xy().0,
            UnitRead::TileY => u.tile_xy().1,
            UnitRead::Id => i64::from(u.id()),
        };
        match self.owner {
            Some(owner) => owner.inspect(|w| {
                let u = crate::world::UnitView::from_world_handle(w, unit).expect("a unit handle");
                project(&u)
            }),
            None => crate::world::RecordRead::scope(|token| {
                let u = crate::units::rec::unit_view(token, unit).expect("a unit handle");
                project(&u)
            }),
        }
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        crate::units::unit_geom::position_of_for_owner(self.owner, unit)
    }
    fn deposit_load(&mut self, unit: u64, container: u64) {
        #[cfg(not(test))]
        crate::units::uu_ffi::ee_units_uu_deposit_load(unit, container);
        #[cfg(test)]
        let _ = (unit, container);
    }
    #[cfg(not(test))]
    fn deposit(&mut self, unit: u64, container: u64) -> Option<Deposit> {
        use crate::units::cu_records::RecordQuery;
        crate::units::goal_view::DepositAt(container).live(unit)
    }
    #[cfg(test)]
    fn deposit(&mut self, unit: u64, container: u64) -> Option<Deposit> {
        crate::world::game_hooks::with_world(|world| Deposit::read(world, unit, container))
    }
    #[cfg(not(test))]
    fn gather_time(&mut self, unit: u64, resource: u64) -> i32 {
        use crate::units::cu_records::RecordQuery;
        crate::units::goal_view::GatherFrom(resource).live(unit).work_ticks()
    }
    #[cfg(test)]
    fn gather_time(&mut self, unit: u64, resource: u64) -> i32 {
        crate::world::game_hooks::with_world(|world| GatherTime::read(world, unit, resource)).work_ticks()
    }
}

#[cfg(test)]
#[path = "goal_split_tests.rs"]
mod tests;
