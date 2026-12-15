//! Scenario queries and edits over world views. The effect host reads typed
//! positions and classes directly.

// the records keep the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use crate::scenario::host::ScenarioRead;

use crate::game_ids::EETerrainType::{kTerrainDeepWater, kTerrainShallowWater};
use crate::scenario::effect::*;
use crate::scenario::fields::EeScenarioObjectFields;

use crate::scenario::unit_change::*;
use crate::unit_ids::EEUnitActionID::kActionGatherResource;
use crate::unit_ids::EEUnitMovementFlag::{kMovementAir, kMovementSea};
use crate::world::view::{ClassView, PlayerView, UnitView, WorldView};

/// Shared read access to the simulation [`crate::World`] at a `scenario` boundary.
#[track_caller]
pub(crate) fn read_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    crate::world::game_hooks::with_world(f)
}

/// Exclusive write access to the simulation [`crate::World`] at a `scenario` boundary.
#[track_caller]
pub(crate) fn write_world<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    crate::world::game_hooks::with_world_mut(f)
}

/// Resolves a unit handle to its typed [`crate::ids::UnitId`] against `w`.
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    w.units().id_of_handle(handle)
}

/// Resolves a unit's complex unit `(handle, UnitId)` from its [`crate::ids::UnitId`] against `w`.
#[cfg(not(test))]
pub(crate) fn complex_of_id_in(w: &crate::World, id: crate::ids::UnitId) -> Option<(u64, crate::ids::UnitId)> {
    let cid = w.units().get(id)?.unit.mComplexUnit?;
    let ch = w.units().handle_of(cid)?;
    Some((ch, cid))
}

/// Reads plain fields of the unit at `handle` under a single [`crate::World`] read lock.
pub(crate) fn read_unit<R>(handle: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    read_world(|w| unit_id_in(w, handle).and_then(|id| w.units().get(id)).map(f))
}

/// A staged player can have a different unit for a saved ID than the global
/// command registry. Resolve its bucket and the complex part in the same arena.
#[cfg(not(test))]
pub(super) enum ScenarioUnit {
    Handle(u64),
    PlayerBucket(u32),
}

#[cfg(not(test))]
impl From<u64> for ScenarioUnit {
    fn from(handle: u64) -> Self {
        Self::Handle(handle)
    }
}

#[cfg(not(test))]
impl ScenarioUnit {
    pub(super) fn complex_in(self, world: &crate::World) -> Option<(u64, crate::ids::UnitId)> {
        let handle = match self {
            Self::Handle(handle) => handle,
            Self::PlayerBucket(id) => crate::units::uu_cases::world_unit_in(world, id),
        };
        complex_of_id_in(world, unit_id_in(world, handle)?)
    }
}

/// Resolve the published slot first, then validate its handle in this world's player arena.
#[cfg(not(test))]
fn published_player_in(world: &crate::World, index: i64) -> Option<u64> {
    Some(WorldView::from_world(world)?.player(usize::try_from(index).ok()?)?.handle())
}

/// Write a view's `Record` in place on the simulation thread, returning the written value.
#[cfg(not(test))]
pub(super) fn put_rec<T, V: Copy>(record: crate::world::view::Record<'_, T>, f: impl FnOnce(&mut T) -> V) -> V {
    // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
    f(unsafe { crate::world::unit_arrays::mut_at(record.ptr() as usize) })
}

pub(super) fn unit_transform(world: &crate::World, handle: u64) -> Option<ee_base::math::types::GeTransformation> {
    let complex = UnitView::from_world_handle(world, handle)?.complex_unit_in(world)?;
    Some(ee_base::math::types::GeTransformation { m: complex.transform_in(world) })
}

pub(super) fn graphic_kind(table: &crate::world::graphic_effects::GraphicEffects, handle: usize) -> GraphicKind {
    let kind = table.active_fields(handle as u64).map_or(0, |f| f.mKind);
    GraphicKind::from_id(kind)
}

pub(super) fn placement_point(x: i32, y: i32, height: f32, terrain: i32) -> ee_base::math::types::Ge3DPoint {
    let water = terrain == kTerrainDeepWater as i32 || terrain == kTerrainShallowWater as i32;
    ee_base::math::types::Ge3DPoint { x: x as f32 + 0.5, y: y as f32 + 0.5, z: if water { 0.0 } else { height } }
}

/// A flare follows a carried unit to its container. An absent tile suppresses it.
pub(super) fn flare_tile(world: &crate::World, handle: u64) -> Option<(i32, i32)> {
    let unit = UnitView::from_world_handle(world, handle)?;
    let complex = unit.complex_unit_in(world)?;
    let target = match complex.container_id() {
        Some(id) => UnitView::from_world_id(world, id)?,
        None => unit,
    };
    target.tile_in(world)?;
    let (x, y) = target.tile_xy();
    Some((x as i32, y as i32))
}

/// `EEEpochCount()`.
fn epoch_count() -> i64 {
    crate::tech::tech_ids::ee_tech_epoch_count() as i64
}

/// `(mDomains & flag) != 0`.
fn domains(k: ClassView, flag: u8) -> bool {
    k.unit_class().fields.mDomains & flag != 0
}

/// Set Favorite Units checks movement and attack capabilities on the same class.
pub(super) fn can_favor(w: &crate::World, slot: crate::scenario::effect_types::Favorite, class: i32) -> bool {
    let Ok(index) = usize::try_from(class) else { return false };
    w.unit_classes().at(index).is_some_and(|k| favorite_eligible(slot, &k.fields))
}

fn favorite_eligible(
    slot: crate::scenario::effect_types::Favorite,
    fields: &crate::world::unit_class_fields::EeUnitsUnitClassFields,
) -> bool {
    use crate::scenario::effect_types::Favorite;
    const NOT_LAND: [u32; 22] = [0, 1, 2, 3, 4, 9, 10, 11, 12, 14, 17, 18, 19, 20, 21, 22, 24, 25, 31, 32, 33, 34];
    let moves = fields.mMaxVelocity > 0.;
    if fields.mIsProjectile || !moves {
        return false;
    }
    let air = fields.mDomains & kMovementAir as u8 != 0;
    let sea = fields.mDomains & kMovementSea as u8 != 0;
    match slot {
        Favorite::Air => air && !fields.mIsLandBuildingClass && fields.mAttack > 0,
        Favorite::Land => {
            !sea && !fields.mIsLandBuildingClass
                && !NOT_LAND.contains(&fields.mCategory)
                && (!air || crate::units::cls_dispatch::flies_over(fields.mCategory as usize, fields.mDomains))
        }
        Favorite::Sea => sea && fields.mAttack > 0,
    }
}

/// `gWorld.GetPlayerIndex(player)`: the last world slot below `mNumPlayers` holding it, -1 for none.
fn player_index(w: &WorldView, player: u64) -> i32 {
    let mut result = -1;
    for i in 0..w.num_players() as usize {
        if w.player(i).map_or(0, |p| p.handle()) == player {
            result = i as i32;
        }
    }
    result
}

fn effect_unit_in(world: &crate::World, view: &WorldView, handle: u64) -> Option<EffectUnit> {
    let u = UnitView::from_world_handle(world, handle)?;
    let complex = u.complex_unit_in(world);
    let class = u.class_in(world);
    let player = u.player_in(world);
    let container = complex.and_then(|c| UnitView::from_world_id(world, c.container_id()?));
    let (x, y) = u.tile_xy();
    Some(EffectUnit {
        id: u.id(),
        complex_handle: complex.map_or(0, |c| c.handle()),
        turns: u
            .unit_fields()
            .mComplexUnit
            .and_then(|id| world.units().get(id))
            .is_some_and(|unit| crate::units::pm_flight::rates_in(world, unit).angular.max > 0.),
        hit_points: u.unit_fields().mHitPoints,
        damaged: u.stats().is_some_and(|s| u.hit_points() < s.max_hit_points()),
        tile: (x as i32, y as i32),
        on_tile: u.tile_in(world).is_some(),
        player: player.map_or(-1, |p| p.id() as i32),
        player_index: player_index(view, player.map_or(0, |p| p.handle())),
        unit_type: class.map_or(0, |k| k.unit_type() as i32),
        category: class.map_or(0, |k| k.category() as u32),
        command: complex.map_or(0, |c| c.command_type()),
        disabled: complex.is_some_and(|c| c.complex_fields().mIsDisabled),
        commandable: complex.is_some_and(|c| c.complex_fields().mIsCommandable),
        deletable: class.is_some_and(|k| k.unit_class().fields.mIsDeletable),
        wall: class.is_some_and(|k| k.wall()),
        has_goal: complex.is_some_and(|c| c.goal_handle() != 0),
        tree: class.is_some_and(|k| k.tree()),
        // Plain units historically answered 0 for a missing complex record.
        container: if complex.is_none() { Some(0) } else { container.map(|c| c.id()) },
        container_type: container.and_then(|c| c.class_in(world)).map_or(0, |k| k.unit_type() as i32),
        air: class.is_some_and(|k| domains(k, kMovementAir as u8)),
        land_building: class.is_some_and(|k| k.land_building()),
        transport: class.is_some_and(|k| k.unit_class().fields.is_transport()),
        drop_site: class.is_some_and(|k| k.unit_class().fields.is_drop_site()),
        garrison: class.map_or(0, |k| k.unit_class().fields.mGarrisonCapacity),
        cargo: complex.map_or(0, |c| c.cargo_len()),
    })
}

/// Read one unit and its linked records under a single world borrow. The part
/// owns resource amounts, while its complex owner owns the runtime counters.
pub(super) fn change_state(world: &crate::World, handle: u64) -> Option<ChangeState> {
    let u = UnitView::from_world_handle(world, handle)?;
    let c = u.complex_unit_in(world);
    let k = u.class_in(world).map(|k| &k.unit_class().fields);
    let s = u.stats().map(|s| &s.upgrade().fields);
    Some(ChangeState {
        complex: c.is_some(),
        hp: u.hit_points() as i32,
        max_hp: u.stats().map_or(0, |s| s.max_hit_points() as i32),
        resource: u.class_in(world).is_some_and(|c| c.category() == 1),
        carry: s.map_or(0, |v| v.mCarryAmount as i32),
        amount: u.resource_amount() as i32,
        gathering: c.is_some_and(|u| u.command_type() == kActionGatherResource as u32),
        resource_type: c.map_or(0, |u| u.resource_type() as u32),
        max_flight: s.map_or(0, |v| v.mFlightTime as i32),
        flight: c.map_or(0, |u| u.complex_fields().mFlightTime as i32),
        capacity: k.map_or(0, |k| k.mGarrisonCapacity as i32),
        garrison: c.map_or(0, |u| u.complex_fields().mGarrisonCount as i32),
        max_ammo: k.map_or(0, |k| k.mAmmunition as u32),
        ammo: c.map_or(0, |u| u.complex_fields().mAmmunition as u32),
        class_scale: k.map_or(0., |k| k.mScale),
        scale: c.map_or(0., |u| u.model_scale()),
        reload: (s.map_or(0, |v| v.mReloadTime as i32), c.map_or(0, |u| u.complex_fields().mReloadTimer as i32)),
        power: (s.map_or(0, |v| v.mPower as i32), c.map_or(0, |u| u.complex_fields().mPower as i32)),
        rotting: (k.map_or(0, |k| k.mRottingTime as i32), c.map_or(0, |u| u.complex_fields().mRottingAwayTime as i32)),
        variables: std::array::from_fn(|i| {
            c.and_then(|u| u.complex_fields().mUnitVariables.get(i).copied()).unwrap_or_default()
        }),
    })
}

/// Only the direct assignments from EEChangeUnit. Virtual actions stay with
/// the host, outside the mutable World borrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UnitEdit {
    ResourceAmount(i32),
    ResourceType(u32),
    FlightTime(i32),
    Variable(usize, i32),
    Ammunition(u32),
    ReloadTimer(i32),
    Power(i32),
    Rotting(i32),
}

impl UnitEdit {
    pub(super) fn apply(self, world: &mut crate::World, handle: u64) -> Option<i64> {
        let id = unit_id_in(world, handle);
        let units = world.units_mut();
        let complex = |id| units.get(id)?.unit.mComplexUnit;
        match self {
            // The host consumed these operations even when no target existed.
            Self::ResourceAmount(amount) => {
                if let Some(u) = id.and_then(|id| units.get_mut(id)) {
                    u.unit.mResourceAmount = amount;
                }
            }
            Self::ResourceType(kind) => {
                if let Some(u) = id.and_then(|id| units.get_mut(id)) {
                    u.unit.mResourceType = kind;
                }
            }
            Self::FlightTime(time) => {
                if let Some(u) = id.and_then(complex).and_then(|cid| units.get_mut(cid)) {
                    u.complex.mFlightTime = time;
                }
            }
            Self::Variable(index, value) => {
                if let Some(slot) = id
                    .and_then(complex)
                    .and_then(|cid| units.get_mut(cid))
                    .and_then(|u| u.complex.mUnitVariables.get_mut(index))
                {
                    *slot = value;
                }
            }
            Self::Ammunition(n) => units.get_mut(complex(id?)?)?.complex.mAmmunition = n,
            Self::ReloadTimer(t) => units.get_mut(complex(id?)?)?.complex.mReloadTimer = t,
            Self::Power(n) => units.get_mut(complex(id?)?)?.complex.mPower = n,
            Self::Rotting(t) => units.get_mut(complex(id?)?)?.complex.mRottingAwayTime = t,
        }
        Some(0)
    }
}

pub(super) fn object_unit(world: &crate::World, handle: u64) -> Option<crate::scenario::host::ObjectUnit> {
    use crate::scenario::host::ObjectUnit;
    let u = UnitView::from_world_handle(world, handle)?;
    let alive = u.hit_points() as i32 > 0;
    let tree = u.class_in(world).is_some_and(|k| k.tree());
    let complex = u.complex_unit_in(world);
    Some(ObjectUnit {
        alive,
        tree,
        complex: complex.is_some(),
        part: complex
            .and_then(|c| c.previous_part_id())
            .and_then(|id| world.units().handle_of(id))
            .is_some_and(|handle| handle != 0),
    })
}

pub(super) struct Catalog<'a>(pub(super) &'a crate::World);
impl super::host::Host for Catalog<'_> {
    fn read(&mut self, op: ScenarioRead) -> i64 {
        super::unit_views::class_read(self.0, op).expect("scenario class filter query")
    }
}

/// Walk the owners in scenario choice order and preserve each linked list's order.
/// The filter reads class slots by type number, which can differ from the unit's own slot.
pub(super) fn matching_player_units(
    world: &crate::World,
    view: Option<WorldView<'_>>,
    players: &[i32],
    filter: &super::object::EeScenarioObjectFilter,
) -> Vec<u32> {
    let mut catalog = Catalog(world);
    let mut matches = Vec::new();
    for &player in players {
        let Some(owner) = view.and_then(|v| v.player(player as usize)) else { continue };
        for unit in owner.units_in(world) {
            let class = unit.class_in(world).map_or(0, |k| k.unit_type() as u32);
            if super::object::accepts_class(&mut catalog, filter, class) {
                matches.push(unit.id());
            }
        }
    }
    matches
}

pub(super) fn map_size(map: crate::world::MapView<'_>) -> (i32, i32) {
    let r = &map.as_map().rts;
    (r.mL195610 as i32, r.mL195614 as i32)
}

pub(super) fn unit_tile(world: &crate::World, handle: u64) -> (i32, i32) {
    world.units().get_by_handle(handle).map(|u| (u.rts.mTileX as i32, u.rts.mTileY as i32)).unwrap_or_default()
}

pub(super) fn line_of_sight(world: &crate::World, handle: u64) -> f32 {
    let Some(c) = UnitView::from_world_handle(world, handle).and_then(|u| u.complex_unit_in(world)) else {
        return 0.;
    };
    c.stats().map_or(0., |s| s.upgrade().fields.mLineOfSight + c.sight())
}

pub(super) fn placement_source(
    world: &crate::World,
    view: WorldView<'_>,
    id: u32,
    mode: u32,
) -> super::placement::PlacementSource {
    use super::placement::PlacementSource;
    let handle = crate::units::uu_cases::world_unit_in_view(world, view, id);
    let Some(unit) = UnitView::from_world_handle(world, handle) else { return PlacementSource::Reuse };
    if unit.hit_points() as i32 <= 0 {
        return PlacementSource::Reuse;
    }
    let (x, y) = unit.tile_xy();
    let (x, y) = (x as i32, y as i32);
    match mode {
        0 => PlacementSource::Radius(x, y, line_of_sight(world, handle)),
        1 => PlacementSource::Radius(x, y, unit.stats().map_or(0., |stats| stats.range())),
        2 => PlacementSource::Adjacent(x, y, unit.class_in(world).map_or(0, |class| class.tile_size() as i32)),
        _ => PlacementSource::Clear,
    }
}

/// The answer to the host's read `op` (`ScenarioRead`; the conditions', objects' and placements' reads that
/// the C++ host answered from the world: EEScenarioHost.cpp's and EESMObject.cpp's cases), or None for the C++
/// host's. The object resolver returns the scenario object `GetScenarioObject(i)`'s record.
pub(super) fn read_from(
    scene: ScenarioContext<'_>,
    op: ScenarioRead,
    object: &dyn Fn(i32) -> Option<EeScenarioObjectFields>,
) -> Option<i64> {
    let Some(w) = scene.view else {
        // These queries historically returned zero when no game world was registered.
        return match op {
            ScenarioRead::Epoch(_) | ScenarioRead::World | ScenarioRead::PlayerHuman(_) => Some(0),
            _ => None,
        };
    };
    // the world's player slot a (none outside the array, as no original index reached)
    let slot = |a: i32| if a < 0 { None } else { w.player(a as usize) };
    let at = |b: i32, len: usize| (b >= 0 && (b as usize) < len).then_some(b as usize);

    let fl = |v: bool| Some(v as i64);
    match op {
        ScenarioRead::World => return Some(w.handle() as i64),
        ScenarioRead::WorldPopulationLimit => return Some(w.player_population_limit()),
        ScenarioRead::NumPlayers => return Some(w.num_players() as i64),
        ScenarioRead::PlayerExists(a) => return fl(slot(a).is_some()),
        ScenarioRead::PlayerHuman(a) => return fl(slot(a).is_some_and(|p| !p.player().objects.mHumanPlayer.is_null())),
        ScenarioRead::Enemy(a, b) => return Some(slot(a)?.enemy(at(b, 17)?) as i64),
        ScenarioRead::Resource(a, b) => return Some(slot(a)?.player().saved.mResourceCaps[at(b, 7)?] as i64),
        ScenarioRead::Statistic(a, b) => {
            return Some(slot(a).map_or(0, |p| p.player().stats_store.last(b as u32 as usize) as i64))
        }
        ScenarioRead::UnitCount(a) => return Some(slot(a)?.player().rts.mUnitCount as i64),
        ScenarioRead::Variable(a, b) => return Some(slot(a)?.player().saved.mScenarioVariables[at(b, 10)?] as i64),
        ScenarioRead::Tribute(a, b) => return Some(slot(a)?.player().saved.mTributes[at(b, 10)?] as i64),
        ScenarioRead::MiningLimit(a) => return Some(slot(a)?.player().fields.mMiningLimit as i64),
        ScenarioRead::ShareBonus(a) => return Some(slot(a)?.player().fields.mShareBonus as i64),
        ScenarioRead::PlayerId(a) => return Some(slot(a)?.player().rts.mPlayerID as i64),
        ScenarioRead::PlayerComputer(a) => return fl(slot(a).is_some_and(|p| p.has_computer_player())),
        ScenarioRead::ComputerDifficulty(a) => {
            return Some(
                slot(a).and_then(|p| p.player().computer.as_deref()).map_or(-1, |cp| cp.fields.mDifficulty as i64),
            );
        }
        ScenarioRead::EpochCount => return Some(epoch_count()),
        ScenarioRead::Epoch(a) => return Some(slot(a).and_then(|p| p.tech_tree()).map_or(0, |k| k.current_epoch())),
        ScenarioRead::TownCount(a) => return Some(slot(a).map_or(0, |p| p.towns_len() as i64)),
        ScenarioRead::ObjectExists(a) => return fl(object(a).is_some()),
        ScenarioRead::ObjectSelectOnMap(a) => return fl(object(a).is_some_and(|o| o.mIsSelectOnMap)),
        ScenarioRead::ObjectSelectedByCheck(a) => return Some(object(a).map_or(0, |o| o.mSelectedByCheck as i64)),
        ScenarioRead::MapTileExists(a, b) => {
            return fl(w.map().and_then(|m| m.tile(a as u32 as i64, b as u32 as i64)).is_some())
        }
        _ => {}
    }
    // A parent object's unit ID and its player bucket must belong to the same
    // world. The parent pick distinguishes a missing unit (-1) from a unit
    // whose class is absent (0).
    let index = match op {
        ScenarioRead::UnitClassType(a)
        | ScenarioRead::UnitPlayer(a)
        | ScenarioRead::UnitCommand(a)
        | ScenarioRead::ObjectFirstUnitType(a) => a as u32,
        _ => return None,
    };
    Some(scene.owner().inspect(|world| {
        let parent = matches!(op, ScenarioRead::ObjectFirstUnitType(_));
        let id = if parent {
            let manager = scene.manager().and_then(|id| world.scenario().manager(id));
            let object = manager
                .and_then(|m| m.lists.list(super::lists::ScenarioElementKind::Objects).get(index as usize))
                .and_then(|&id| world.scenario().element(id)?.as_object());
            let Some(id) = super::read_compose::first_unit_id(object) else { return -1 };
            id
        } else {
            index
        };
        let handle = crate::units::uu_cases::world_unit_in_view(world, w, id);
        if parent && handle == 0 {
            return -1;
        }
        let Some(u) = UnitView::from_world_handle(world, handle) else { return 0 };
        match op {
            ScenarioRead::UnitPlayer(_) => u.player_in(world).map_or(0, |p| p.id() as i64),
            ScenarioRead::UnitCommand(_) => u.complex_unit_in(world).map_or(0, |c| c.command_type() as i64),
            _ => u.class_in(world).map_or(0, |class| {
                if parent {
                    class.unit_type() as i32 as i64
                } else {
                    class.unit_type() as i64
                }
            }),
        }
    }))
}

/// A caller-scoped view of the scenario's published game records. Callbacks
/// may change the current manager, player slots and clock, so retain only the
/// stable world address and read individual fields at the point of use.
#[derive(Clone, Copy, Default)]
pub(crate) struct ScenarioContext<'w> {
    // Only live triggers and pending effects access the unit arena.
    // Media, text and snapshot contexts can run without a live world.
    pub(super) owner: Option<&'w dyn crate::world::game_hooks::GameWorld>,
    pub view: Option<WorldView<'w>>,
    pub random: Option<&'w ee_base::random::RandomStream>,
    pub recording: Option<&'w crate::app::capture::Recording>,
}
impl<'w> From<WorldView<'w>> for ScenarioContext<'w> {
    fn from(view: WorldView<'w>) -> Self {
        Self { view: Some(view), ..Default::default() }
    }
}
impl<'w> ScenarioContext<'w> {
    #[cfg(not(test))]
    pub(super) fn update_player(self, index: i64, update: impl FnOnce(&mut crate::world::Player)) {
        self.owner().update(|world| {
            let id = published_player_in(world, index).and_then(|handle| world.player_id_of_addr(handle as usize));
            if let Some(player) = id.and_then(|id| world.player_mut(id)) {
                update(player);
            }
        });
    }

    /// Mutates player `player_index`'s `EeCpFields` under a single [`crate::World`] write lock.
    #[cfg(not(test))]
    pub(super) fn edit_computer(self, player_index: i64, f: &mut dyn FnMut(&mut crate::cp::fields::EeCpFields)) {
        self.update_player(player_index, |p| {
            if let Some(cp) = p.computer.as_deref_mut() {
                f(&mut cp.fields);
            }
        });
    }

    #[cfg(not(test))]
    pub(super) fn effect_unit(self, id: u32) -> Option<EffectUnit> {
        self.saved_unit(id as i32, |world, handle| {
            let view = WorldView::from_world(world)?;
            effect_unit_in(world, &view, handle)
        })
    }

    #[cfg(not(test))]
    pub(super) fn live(
        view: WorldView<'w>,
        owner: &'w dyn crate::world::game_hooks::GameWorld,
        shared: &'w crate::world::game_hooks::SharedWorld,
    ) -> Self {
        Self { owner: Some(owner), view: Some(view), random: Some(&shared.random), recording: Some(&shared.recording) }
    }
    pub(super) fn owner(self) -> &'w dyn crate::world::game_hooks::GameWorld {
        self.owner.expect("live scenario effect requires its session owner")
    }

    #[cfg(not(test))]
    pub(super) fn inspect_or_global<R>(self, f: impl FnOnce(&crate::World) -> R) -> R {
        match self.owner {
            Some(owner) => owner.inspect(f),
            None => read_world(f),
        }
    }

    pub(super) fn update_or_global<R>(self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        match self.owner {
            Some(owner) => owner.update(f),
            None => write_world(f),
        }
    }

    #[cfg(not(test))]
    pub(super) fn current_lists<R>(self, read: impl FnOnce(super::store::ScenarioLists<'_>) -> R) -> R {
        self.owner().inspect(|world| {
            read(super::store::ScenarioLists::new(world.scenario(), super::entry::current_manager_in(world)))
        })
    }

    #[cfg(not(test))]
    pub(super) fn saved_unit<R>(self, id: i32, inspect: impl FnOnce(&crate::World, u64) -> R) -> R {
        self.owner().inspect(|world| {
            let handle = crate::units::uu_cases::world_unit_in(world, id as u32);
            inspect(world, handle)
        })
    }

    #[cfg(not(test))]
    pub(super) fn complex<R>(
        self,
        source: impl Into<ScenarioUnit>,
        inspect: impl FnOnce(&crate::World, u64, &crate::world::unit::Unit) -> R,
    ) -> Option<R> {
        self.owner().inspect(|world| {
            let (handle, id) = source.into().complex_in(world)?;
            world.units().get(id).map(|unit| inspect(world, handle, unit))
        })
    }

    #[cfg(not(test))]
    pub(super) fn edit_complex(
        self,
        source: impl Into<ScenarioUnit>,
        edit: impl FnOnce(&mut crate::world::unit::Unit),
    ) {
        self.owner().update(|world| {
            let Some((_, id)) = source.into().complex_in(world) else { return };
            if let Some(unit) = world.units_mut().get_mut(id) {
                edit(unit);
            }
        });
    }

    #[cfg(not(test))]
    pub(super) fn complex_unit(self, id: u32) -> u64 {
        self.complex(ScenarioUnit::PlayerBucket(id), |_, handle, _| handle).unwrap_or_default()
    }

    #[cfg(not(test))]
    pub(super) fn tile<R>(self, x: i32, y: i32, inspect: impl FnOnce(&crate::world::Tile) -> R) -> Option<R> {
        self.owner().inspect(|world| world.map()?.tile(x.into(), y.into()).map(inspect))
    }

    pub fn capturing(self) -> bool {
        self.recording.is_some_and(crate::app::capture::Recording::active)
    }

    pub fn seed(self) -> u32 {
        self.random.map_or(0, ee_base::random::RandomStream::seed)
    }
    pub fn draw(self, low: i32, high: i32) -> i32 {
        self.random.expect("scenario execution requires its simulation stream").generate_int(low, high)
    }

    pub fn manager(self) -> Option<crate::ids::ScenarioManagerId> {
        crate::ids::ScenarioManagerId::from_raw(self.view?.fields().get().mScenarioManager as usize as u64)
    }
    pub fn cinematic(self) -> bool {
        self.view.is_some_and(|view| view.in_cinematic())
    }
    pub fn players(self) -> usize {
        self.view.map_or(0, |view| view.num_players() as usize)
    }
    pub fn player(self, index: usize) -> Option<u64> {
        self.view?.player(index).map(|p| p.handle())
    }
    pub fn time_of_day(self) -> f32 {
        self.view.map_or(0., |view| view.fields().get().mTimeOfDay)
    }
}

#[cfg(test)]
pub(crate) fn in_cinematic() -> bool {
    read_world(|world| WorldView::from_world(world).is_some_and(|view| view.in_cinematic()))
}

#[cfg(not(test))]
pub(super) fn capture_clock(
    world: Option<WorldView<'_>>,
    progress: impl FnOnce() -> (u32, u32),
) -> crate::scenario::sm_capture::CaptureClock {
    use crate::scenario::sm_capture::CaptureClock;
    let Some(w) = world else { return CaptureClock::default() };
    let fields = w.fields().get();
    let mut state = CaptureClock {
        time: fields.mTimeOfDay,
        speed: w.game_speed(),
        running: w.physics().is_some_and(|r| r.mTimeOfDayRuns),
        cinematic: w.in_cinematic(),
        ..Default::default()
    };
    state.weather = w.weather_enabled();
    (state.keys, state.path) = progress();
    state
}

#[derive(Default)]
pub(super) struct CapturePlayer {
    pub result: u32,
    pub sees_all: bool,
    pub observer: bool,
    pub enemies: Vec<i32>,
    pub patrols: u32,
    pub available: u32,
    pub maximum: u32,
    pub favorites: Option<[u32; 3]>,
    pub difficulty: i32,
    pub resources: [i32; 7],
    pub share: i32,
    pub variables: [u32; 10],
    pub tributes: [u32; 10],
    pub mining: i32,
}
pub(super) fn capture_player(world: &crate::World, player: u64, players: usize) -> CapturePlayer {
    let Some(p) = world.player_by_handle(player).map(PlayerView::from_player) else {
        return CapturePlayer { difficulty: -1, enemies: vec![0; players], ..Default::default() };
    };
    let d = p.player();
    let cp = p.computer_player_handle();
    let (favorites, difficulty) = if cp == 0 {
        (None, -1)
    } else {
        world.player_by_handle(cp).and_then(|c| c.computer.as_deref()).map_or((Some([0; 3]), 0), |c| {
            let f = &c.fields;
            (
                Some([f.mFavoriteLandType as u32, f.mFavoriteSeaType as u32, f.mFavoriteAirType as u32]),
                f.mDifficulty as i32,
            )
        })
    };
    CapturePlayer {
        result: d.saved.mGameResult as u32,
        sees_all: p.sees_all(),
        observer: p.observer(),
        enemies: (0..players).map(|i| p.enemy(i) as i32).collect(),
        patrols: p.list(crate::units::player_lists::PlayerList::Patrols).len() as u32,
        available: d.civilization.mAvailablePoints as u32,
        maximum: d.civilization.mMaxPoints as u32,
        favorites,
        difficulty,
        resources: d.saved.mResourceCaps,
        share: d.fields.mShareBonus as i32,
        variables: d.saved.mScenarioVariables,
        tributes: d.saved.mTributes,
        mining: d.fields.mMiningLimit as i32,
    }
}

pub(super) fn capture_placed_after(world: &crate::World, previous: Option<u64>) -> std::ops::ControlFlow<u32, u64> {
    let units = world.units();
    let next = match previous {
        None => units.first_placed().map_or(0, |unit| unit.as_handle()),
        Some(handle) => units.get_by_handle(handle).and_then(|unit| unit.tile_node).map_or(0, |node| node.next as u64),
    };
    if next == 0 {
        std::ops::ControlFlow::Break(crate::ai::checksum(world))
    } else {
        std::ops::ControlFlow::Continue(next)
    }
}

pub(super) struct CaptureComplex {
    pub location: [[f32; 4]; 4],
    pub command: u32,
    pub goal_kind: i32,
    pub queues: Vec<Vec<i32>>,
    pub flags: u32,
    pub behavior: u64,
    pub container: i32,
    pub flight: u32,
    pub ammunition: u32,
    pub cargo: u32,
    pub garrison: u32,
    pub scale: f32,
    pub reload: i32,
    pub power: i32,
    pub rotting: i32,
    pub built: bool,
    pub paused: bool,
    pub variables: Vec<i32>,
}

#[derive(Default)]
pub(super) struct CaptureUnit {
    pub name: Vec<u8>,
    pub player: i32,
    pub hp: i32,
    pub x: i32,
    pub y: i32,
    pub amount: i32,
    pub resource: i32,
    pub tile: bool,
    pub complex: Option<CaptureComplex>,
}

/// The checksum runs first. Resolve the upgrade, goal queues and transform
/// from the same unit generation before invoking any further host code.
pub(super) fn capture_unit(w: &crate::World, unit: u64) -> CaptureUnit {
    let Some(u) = UnitView::from_world_handle(w, unit) else {
        return CaptureUnit { player: -1, ..Default::default() };
    };
    let complex = u.unit_fields().mComplexUnit.and_then(|id| {
        let c = UnitView::from_world_id(w, id).filter(UnitView::is_complex)?;
        let data = w.units().get(id)?;
        let f = c.complex_fields();
        let flags = [f.mIsDisabled, f.mIsCommandable, f.mIsDeletable, f.mIsLocked, f.mIsDetachedFromAI]
            .into_iter()
            .enumerate()
            .fold(0, |bits, (i, value)| bits | ((value as u32) << i));
        Some(CaptureComplex {
            location: data.physical_model.location.m,
            command: c.command_type() as u32,
            goal_kind: capture_goal_kind(w, c.goal_handle()),
            queues: (0..data.goal_queues().len())
                .map(|index| {
                    data.owned_goal_queue(index).map_or_else(Vec::new, |queue| {
                        queue.goals.iter().map(|&goal| capture_goal_kind(w, goal)).collect()
                    })
                })
                .collect(),
            flags,
            behavior: c.behavior_handle() as u64,
            container: c
                .container_id()
                .and_then(|id| UnitView::from_world_id(w, id))
                .map_or(-1, |unit| unit.id() as i32),
            flight: f.mFlightTime as u32,
            ammunition: f.mAmmunition as u32,
            cargo: c.cargo_len() as u32,
            garrison: f.mGarrisonCount as u32,
            scale: data.physical_model.scale,
            reload: f.mReloadTimer as i32,
            power: f.mPower as i32,
            rotting: f.mRottingAwayTime as i32,
            built: f.mIsBuilt,
            paused: f.mIsAnimationPaused,
            variables: f.mUnitVariables.clone(),
        })
    });
    let (x, y) = u.tile_xy();
    let stats = crate::ids::StatsHandle::opt_u64(u.unit_fields().mStats);
    CaptureUnit {
        name: w.upgrade(stats).map(|upgrade| upgrade.name().bytes_vec()).unwrap_or_default(),
        player: u.player_in(w).map_or(-1, |p| p.id() as i32),
        hp: u.hit_points() as i32,
        x: x as i32,
        y: y as i32,
        amount: u.resource_amount() as i32,
        resource: u.resource_type() as i32,
        tile: u.has_tile_node(),
        complex,
    }
}

fn capture_goal_kind(world: &crate::World, goal: u64) -> i32 {
    if goal == 0 {
        -1
    } else {
        crate::units::goal_obj::goal_kind_at_in(world, goal as usize) as i32
    }
}

/// Cinematic key operations borrow the actual source or destination field for one call.
pub enum ScenarioCameraCommand<'a> {
    ResetPath,
    ClearA,
    ClearB,
    TurnReset,
    SetMode(i32),
    SetChanged,
    Update,
    SetZoom(f32),
    SetOffset(&'a ee_base::math::types::Ge3DPoint),
    SetLocation(&'a ee_base::math::types::Ge3DPoint),
    SetViewTurn(&'a ee_base::math::types::GeTransformation),
    SetOffsetTurn(&'a ee_base::math::types::GeTransformation),
    GetOffset(&'a mut ee_base::math::types::Ge3DPoint),
    GetLocation(&'a mut ee_base::math::types::Ge3DPoint),
    GetViewTurn(&'a mut ee_base::math::types::GeTransformation),
    GetOffsetTurn(&'a mut ee_base::math::types::GeTransformation),
}

fn save_key(key: &mut crate::scenario::store::ScenarioCameraKey, mut call: impl FnMut(ScenarioCameraCommand<'_>)) {
    use ScenarioCameraCommand::*;
    call(GetOffset(&mut key.offset));
    call(GetLocation(&mut key.focus));
    call(GetViewTurn(&mut key.view_turn));
    call(GetOffsetTurn(&mut key.offset_turn));
}
fn restore_key(key: &crate::scenario::store::ScenarioCameraKey, mut call: impl FnMut(ScenarioCameraCommand<'_>)) {
    use ScenarioCameraCommand::*;
    call(SetOffset(&key.offset));
    call(SetLocation(&key.focus));
    call(SetViewTurn(&key.view_turn));
    call(SetOffsetTurn(&key.offset_turn));
}

/// Camera operations supplied by the caller for this scenario step.
pub struct ScenarioCamera {
    pub session: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
    pub command: fn(&crate::world::game_hooks::SharedWorld, ScenarioCameraCommand<'_>),
    pub mode: fn(&crate::world::camera_targets::CameraTargets) -> i32,
    pub path_progress: fn(&crate::world::camera_targets::CameraTargets) -> (u32, u32),
}

impl ScenarioCamera {
    pub fn apply(&self, command: ScenarioCameraCommand<'_>) {
        (self.command)(&self.session, command);
    }
}

#[cfg(not(test))]
impl ScenarioCamera {
    pub(super) fn save_camera(
        &self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        mid: crate::ids::ScenarioManagerId,
    ) {
        let mut key = owner.inspect(|w| w.scenario().manager(mid).map(|m| m.camera_key)).expect("live manager");
        save_key(&mut key, |cmd| self.apply(cmd));
        owner.update(|w| {
            if let Some(m) = w.scenario_mut().manager_mut(mid) {
                m.camera_key = key;
            }
        });
        let mode = (self.mode)(&self.session.camera);
        owner.update(|w| {
            if let Some(m) = w.scenario_mut().manager_mut(mid) {
                m.fields.mSavedCameraMode = mode;
            }
        });
        let zoom = self.session.camera.zoom();
        owner.update(|w| {
            if let Some(m) = w.scenario_mut().manager_mut(mid) {
                m.fields.mSavedZoom = zoom;
            }
        });
        self.reset_camera();
    }
    fn reset_camera(&self) {
        self.apply(ScenarioCameraCommand::ResetPath);
        self.apply(ScenarioCameraCommand::ClearB);
        self.apply(ScenarioCameraCommand::ClearA);
    }
    pub(super) fn restore_camera(
        &self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        mid: crate::ids::ScenarioManagerId,
    ) {
        self.reset_camera();
        self.apply(ScenarioCameraCommand::TurnReset);
        let mode =
            owner.inspect(|w| w.scenario().manager(mid).map(|m| m.fields.mSavedCameraMode)).expect("live manager");
        self.apply(ScenarioCameraCommand::SetMode(mode));
        let zoom = owner.inspect(|w| w.scenario().manager(mid).map(|m| m.fields.mSavedZoom)).expect("live manager");
        self.apply(ScenarioCameraCommand::SetZoom(zoom));
        let key = owner.inspect(|w| w.scenario().manager(mid).map(|m| m.camera_key)).expect("live manager");
        restore_key(&key, |cmd| self.apply(cmd));
        self.apply(ScenarioCameraCommand::SetChanged);
        self.apply(ScenarioCameraCommand::Update);
    }
    pub(super) fn clear_dialog_camera(&self) {
        self.apply(ScenarioCameraCommand::ClearA);
        self.apply(ScenarioCameraCommand::ClearB);
        self.apply(ScenarioCameraCommand::SetMode(0));
    }
}

#[cfg(not(test))]
pub(super) fn set_in_cinematic(view: WorldView<'_>, enabled: bool) {
    put_rec(view.fields(), |f| f.mInCinematic = enabled);
}
#[cfg(not(test))]
pub(super) fn copy_selection(scene: ScenarioContext<'_>, index: u32) {
    let groups = scene.owner().inspect(|world| {
        let handle = scene.player(index as usize)?;
        let o = &world.player_by_handle(handle)?.objects;
        Some((o.mSelectedGroup, o.mActiveGroup))
    });
    if let Some((selected, active)) = groups {
        crate::units::group_obj::copy_selection(
            &mut crate::units::group_host::GameGroups,
            selected.cast(),
            active.cast(),
        );
    }
}
#[cfg(test)]
#[path = "world_views_tests.rs"]
mod tests;

#[test]
fn scenario_draws_only_advance_the_selected_session() {
    let a = crate::World::new();
    let b = crate::World::new();
    let expected = ee_base::random::RandomStream::default();
    let ctx = ScenarioContext {
        owner: None,
        view: None,
        random: Some(&a.shared.random),
        recording: Some(&a.shared.recording),
    };
    let before = b.shared.random.seed();
    assert_eq!(ctx.draw(-2, 8), expected.generate_int(-2, 8));
    assert_eq!(a.shared.random.seed(), expected.seed());
    assert_eq!(ctx.seed(), expected.seed());
    assert_eq!(ScenarioContext::default().seed(), 0);
    assert_ne!(a.shared.random.seed(), before);
    assert_eq!(b.shared.random.seed(), before);
}

#[cfg(test)]
pub(super) struct TestOwner(std::sync::Mutex<crate::world::game_hooks::WorldAccess>);

#[cfg(test)]
impl TestOwner {
    pub(super) fn new() -> Self {
        Self(std::sync::Mutex::new(crate::world::game_hooks::WorldAccess::new(crate::World::new())))
    }

    pub(super) fn inspect<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
        self.0.try_lock().expect("non-reentrant scenario World read").inspect(f)
    }

    pub(super) fn update<R>(&self, f: impl FnOnce(&mut crate::World) -> R) -> R {
        self.0.try_lock().expect("non-reentrant scenario World write").update(f)
    }

    pub(super) fn scene(&self) -> ScenarioContext<'_> {
        ScenarioContext { owner: Some(self), ..Default::default() }
    }
}

#[cfg(test)]
impl crate::world::game_hooks::GameWorld for TestOwner {
    fn read(&self, caller: &'static std::panic::Location<'static>, inspect: &mut dyn FnMut(&crate::World)) {
        self.0.try_lock().expect("non-reentrant scenario World read").read(caller, inspect);
    }
    fn write(&self, caller: &'static std::panic::Location<'static>, edit: &mut dyn FnMut(&mut crate::World)) {
        self.0.try_lock().expect("non-reentrant scenario World write").write(caller, edit);
    }
}

#[cfg(test)]
pub(super) fn fixture_scene(view: Option<WorldView<'_>>) -> ScenarioContext<'_> {
    use std::panic::Location;
    struct Arena;
    impl crate::world::game_hooks::GameWorld for Arena {
        fn read(&self, _: &'static Location<'static>, inspect: &mut dyn FnMut(&crate::World)) {
            read_world(inspect);
        }
        fn write(&self, _: &'static Location<'static>, edit: &mut dyn FnMut(&mut crate::World)) {
            write_world(edit);
        }
    }
    ScenarioContext { view, owner: Some(&Arena), ..Default::default() }
}
