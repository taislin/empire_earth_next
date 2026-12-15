//! Reads may evaluate a condition or object, or advance the random stream.
//! Keep each query in the same order as its caller's decision.

use crate::scenario::objeval::ObjectEdit;
use crate::scenario::placement::TileQuery;
use crate::scenario::player::PlayerChange;
/// The inputs to a single scenario query. No query holds a world borrow.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ScenarioRead {
    NumPlayers,
    PlayerExists(i32),
    PlayerHuman(i32),
    PlayerComputer(i32),
    Random(i32, i32),
    Enemy(i32, i32),
    Resource(i32, i32),
    Population(i32),
    PopulationLimit(i32),
    UnitCount(i32),
    ComputerDifficulty(i32),
    Variable(i32, i32),
    Tribute(i32, i32),
    Statistic(i32, i32),
    MiningLimit(i32),
    EpochCount,
    Epoch(i32),
    Object(i32),
    Difficulty,
    ChatContains,
    Condition(i32),
    Continent(i32, i32),
    TownCount(i32),
    TownContains(i32, i32, i32, i32),
    UnitHasComplex,
    ClassCount,
    ClassExists(i32),
    ClassSelectable(i32),
    ClassCategory(i32),
    ClassEpoch(i32),
    ClassFamily(i32),
    ClassAiKind(i32),
    ClassType(i32),
    CategoryInSet(i32, i32),
    UnitSetCount,
    UnitSetHas(i32, i32),
    ObjectExists(i32),
    ObjectSelectOnMap(i32),
    ObjectFirstUnitType(i32),
    ObjectPick(i32),
    CaptureSeed,
    ShareBonus(i32),
    WorldPopulationLimit,
    PlayerId(i32),
    ContextUnitCount,
    ContextUnitAt(i32),
    EvaluateObject(i32, i32),
    UnitClassType(i32),
    UnitPlayer(i32),
    UnitCommand(i32),
    UnitAttribute(i32, i32, i32),
    UnitSelectedBy(i32, i32),
    UnitSeenBy(i32, i32),
    AreaContainsUnit(i32, i32),
    AreaContainsTile(i32, i32, i32),
    ObjectUnitCount(i32),
    ObjectUnitAt(i32, i32),
    ObjectSelectedByCheck(i32),
    ClassTileSize(i32),
    BlockTakes(i32, i32, i32, i32),
    MapTileDry(i32, i32),
    UnitCanReachTile(i32, i32, i32),
    UnitInReach(i32, i32),
    MapTileExists(i32, i32),
    ContextUnit,
    World,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ObjectUnit {
    pub alive: bool,
    pub tree: bool,
    pub complex: bool,
    pub part: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TriggerState {
    pub fired: bool,
    pub on: bool,
}

/// Only running effects can issue orders. Object queries need just `Host`.
pub trait EffectHost:
    Host
    + super::class_effects::ClassEffects
    + super::player_effects::PlayerEffects
    + super::group_orders::GroupOrders
    + super::placement_effects::PlacementEffects
    + super::transport_orders::TransportOrders
    + super::unit_effects::UnitEffects
    + super::technology_effects::TechnologyEffects
    + super::media_effects::MediaEffects
    + super::calamity_effects::CalamityEffects
    + super::object_effects::ObjectEffects
{
}
#[cfg(not(test))]
impl<G: super::entry::ScenarioGame> EffectHost for EeScenarioHost<'_, G> {}
#[cfg(test)]
impl<T: Host> EffectHost for T {}

pub trait Host {
    fn eligible_classes(&mut self, family: u32) -> Vec<i32>
    where
        Self: Sized,
    {
        super::object::eligible_classes(self, family)
    }
    fn trigger_state(&mut self, _index: u32) -> Option<TriggerState> {
        panic!("unexpected trigger query")
    }
    fn technology_available(&mut self, _player: i32, _technology: i32) -> bool {
        panic!("unexpected technology query")
    }
    fn object_unit(&mut self, _id: i32) -> Option<ObjectUnit> {
        panic!("unexpected object unit query")
    }
    fn scenario_time_ms(&mut self) -> f32 {
        panic!("unexpected scenario_time_ms query")
    }
    fn time_of_day(&mut self) -> f32 {
        panic!("unexpected time_of_day query")
    }
    fn continent_center(&mut self, _continent: i32) -> (i32, i32) {
        panic!("unexpected continent_center query")
    }
    fn town_center(&mut self, _player: i32, _town: i32) -> (i32, i32) {
        panic!("unexpected town_center query")
    }
    fn context_tile(&mut self) -> (i32, i32) {
        panic!("unexpected context_tile query")
    }
    fn previous_tile(&mut self) -> (i32, i32) {
        panic!("unexpected previous_tile query")
    }
    fn rebuild_player_units(&mut self, _players: &[i32], _filter: &super::object::EeScenarioObjectFilter) {
        panic!("unexpected player unit evaluation")
    }
    fn map_size(&mut self) -> (i32, i32) {
        panic!("unexpected map_size query")
    }
    fn unit_tile(&mut self, _id: i32) -> (i32, i32) {
        panic!("unexpected unit_tile query")
    }
    fn line_of_sight(&mut self, _id: i32) -> f32 {
        panic!("unexpected line_of_sight query")
    }
    fn placement_sources(&mut self, _object: i32, _mode: u32) -> Vec<super::placement::PlacementSource> {
        panic!("unexpected placement query")
    }
    fn footprint_distance(&mut self, _id: i32, _tile: (i32, i32)) -> f32 {
        panic!("unexpected footprint_distance query")
    }
    fn nearest_tile(&mut self, _id: i32, _other: i32) -> (i32, i32) {
        panic!("unexpected nearest_tile query")
    }

    fn read(&mut self, op: ScenarioRead) -> i64;
    /// TEST ONLY: a player choice's capture record (SMCP: the choice, the single flag, the result, the players or
    /// `None` for a caller without a list, the seed before).
    fn players(&mut self, _kind: i32, _single: bool, _result: i32, _players: Option<&[i32]>, _seed: u32) {}
    /// A read of two arguments.
    fn change_player(&mut self, _player: i32, _change: PlayerChange) {}
    fn edit_object(&mut self, _edit: ObjectEdit) {}
    fn create_unit(&mut self, _player: i32, _unit_type: i32, _create: bool, _index: u32) {}
    /// A tile list the world makes (`TileQuery`), in its order.
    fn tiles(&mut self, _op: TileQuery) -> Vec<(i32, i32)> {
        Vec::new()
    }
    /// Unit handles in tile-list order, isolated from any effects created during the walk.
    fn tile_units(&mut self, _x: i32, _y: i32) -> Vec<u64> {
        Vec::new()
    }
    /// An area's unset and off-map flags, or None for a missing area.
    fn area_state(&mut self, _index: u32) -> Option<(bool, bool)> {
        None
    }
    fn area_center(&mut self, _index: u32) -> (i32, i32) {
        (0, 0)
    }
    fn tile_height(&mut self, _x: i32, _y: i32) -> Option<f32> {
        None
    }
    fn flare_unit_tile(&mut self, _id: u32) -> Option<(i32, i32)> {
        None
    }
    fn goal_load_tile(&mut self) -> [i32; 2] {
        [0; 2]
    }
    fn camera_point(&mut self, _start: bool, _point: ee_base::math::types::Ge3DPoint) {}
    fn can_favor(&mut self, _slot: crate::scenario::effect_types::Favorite, _class: i32) -> bool {
        false
    }
    fn load_graphic(&mut self, _index: u32) -> Option<(usize, crate::scenario::effect::GraphicKind)> {
        None
    }
    fn unload_graphic(&mut self, _graphic: usize) {}
    fn weather(&mut self, _graphic: usize, _tiles: &[[i32; 2]]) {}
    fn place_graphic(&mut self, _graphic: usize, _tile: (i32, i32)) {}
    fn graphic_between(&mut self, _graphic: usize, _ids: [u32; 2]) {}
    fn graphic_on_unit(&mut self, _graphic: usize, _id: u32) {}
    fn effect_unit(&mut self, _id: u32) -> Option<crate::scenario::effect::EffectUnit> {
        None
    }
    /// Record a call in the legacy scenario replay fixture.
    #[cfg(test)]
    fn record(&mut self, _tag: super::effect_trace::Trace, _args: &[i64]) -> i64 {
        0
    }
    /// `GetScenarioObject(index)`'s numbers, `None` for no object.
    fn object(&mut self, _index: i32) -> Option<crate::scenario::fields::EeScenarioObjectFields> {
        None
    }
}

/// Typed target for a scenario host call (`EeScenarioHostContext` or `EeScenarioRun`).
pub enum ScenarioHostTarget<'a> {
    Host(&'a mut crate::scenario::entry::EeScenarioHostContext),
    Run(&'a mut crate::scenario::run_state::EeScenarioRun),
}

impl ScenarioHostTarget<'_> {
    #[inline]
    pub fn host(&self) -> &crate::scenario::entry::EeScenarioHostContext {
        match self {
            Self::Host(h) => h,
            Self::Run(r) => &r.ctx,
        }
    }

    #[inline]
    pub fn host_mut(&mut self) -> &mut crate::scenario::entry::EeScenarioHostContext {
        match self {
            Self::Host(h) => h,
            Self::Run(r) => &mut r.ctx,
        }
    }
    #[inline]
    pub fn run_mut(&mut self) -> Option<&mut crate::scenario::run_state::EeScenarioRun> {
        match self {
            Self::Host(_) => None,
            Self::Run(r) => Some(r),
        }
    }
    #[inline]
    pub fn run_state_mut(&mut self) -> Option<&mut crate::scenario::run_state::EeScenarioRunState> {
        self.run_mut().map(|r| &mut r.state)
    }
}

/// The active scenario context, bound to the caller's game implementation.
#[cfg(not(test))]
pub struct EeScenarioHost<'a, G> {
    pub(super) scene: crate::scenario::world_views::ScenarioContext<'a>,
    pub ctx: ScenarioHostTarget<'a>,
    pub(crate) game: std::marker::PhantomData<G>,
}

#[cfg(not(test))]
impl<G: crate::scenario::entry::ScenarioGame> EeScenarioHost<'_, G> {
    fn call_read(&mut self, op: ScenarioRead) -> i64 {
        crate::scenario::entry::read::<G>(self.scene, &mut self.ctx, op)
    }
}

#[cfg(not(test))]
impl<G: crate::scenario::entry::ScenarioGame> Host for EeScenarioHost<'_, G> {
    fn scenario_time_ms(&mut self) -> f32 {
        self.scene.current_lists(|lists| lists.manager().map_or(0., |m| m.fields.mTime))
    }

    fn time_of_day(&mut self) -> f32 {
        self.scene.time_of_day()
    }

    fn trigger_state(&mut self, index: u32) -> Option<TriggerState> {
        self.scene.current_lists(|lists| {
            let r = lists.trigger(index as usize)?;
            Some(TriggerState { fired: r.mFields.mHasFired, on: r.mFields.mIsOn })
        })
    }
    fn technology_available(&mut self, player: i32, technology: i32) -> bool {
        crate::scenario::tech_native::technology_available_in(self.scene, player, technology)
    }
    fn object_unit(&mut self, id: i32) -> Option<ObjectUnit> {
        self.scene.saved_unit(id, crate::scenario::world_views::object_unit)
    }

    fn continent_center(&mut self, continent: i32) -> (i32, i32) {
        let center = crate::astar::world_view::registered().continent_center(continent as u16);
        (center.x, center.y)
    }

    fn town_center(&mut self, player: i32, town: i32) -> (i32, i32) {
        self.scene
            .owner()
            .inspect(|w| {
                let t = crate::units::player_lists::town_area_in(
                    w,
                    self.scene.player(player as usize)?,
                    town as u32 as usize,
                )?;
                Some((t.hull_center.x, t.hull_center.y))
            })
            .unwrap_or_default()
    }

    fn context_tile(&mut self) -> (i32, i32) {
        self.scene.owner().inspect(|world| crate::scenario::world_views::unit_tile(world, self.ctx.host().unit as u64))
    }

    fn previous_tile(&mut self) -> (i32, i32) {
        self.scene
            .complex(self.ctx.host().unit as u64, |_, _, u| (u.complex.mU0DC.x as i32, u.complex.mU0DC.y as i32))
            .unwrap_or_default()
    }

    fn eligible_classes(&mut self, family: u32) -> Vec<i32> {
        // Object-parent recursion and RNG both run outside this borrow.
        self.scene
            .owner()
            .inspect(|world| super::object::eligible_classes(&mut super::world_views::Catalog(world), family))
    }

    fn rebuild_player_units(&mut self, players: &[i32], filter: &super::object::EeScenarioObjectFilter) {
        let object = super::entry::opt_elem_id(self.ctx.host().object).expect("live scenario object");
        self.scene.owner().update(|world| {
            let ids = super::world_views::matching_player_units(world, self.scene.view, players, filter);
            let target =
                world.scenario_mut().element_mut(object).and_then(|o| o.as_object_mut()).expect("live scenario object");
            target.mUnits.items = ids;
        });
    }

    fn map_size(&mut self) -> (i32, i32) {
        self.scene.view.and_then(|view| view.map()).map(crate::scenario::world_views::map_size).unwrap_or_default()
    }

    fn unit_tile(&mut self, id: i32) -> (i32, i32) {
        self.scene.saved_unit(id, |world, handle| {
            world.units().get_by_handle(handle).map(|u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or_default()
        })
    }

    fn line_of_sight(&mut self, id: i32) -> f32 {
        self.scene.saved_unit(id, crate::scenario::world_views::line_of_sight)
    }

    fn placement_sources(&mut self, object: i32, mode: u32) -> Vec<super::placement::PlacementSource> {
        use super::lists::ScenarioElementKind;
        let view = self.scene.view.expect("placement world");
        let manager = self.scene.manager().expect("placement manager");
        self.scene.owner().inspect(|world| {
            let store = world.scenario();
            let id =
                store.manager(manager).expect("live manager").lists.list(ScenarioElementKind::Objects)[object as usize];
            let units = &store.element(id).and_then(|e| e.as_object()).expect("live object").mUnits.items;
            units.iter().map(|&id| super::world_views::placement_source(world, view, id, mode)).collect()
        })
    }

    fn footprint_distance(&mut self, id: i32, (x, y): (i32, i32)) -> f32 {
        let unit = self.scene.saved_unit(id, |_, unit| unit);
        let (mut tx, mut ty) = (0, 0);
        crate::units::uu_adapt::ee_units_uu_footprint_distance(unit, x, y, &mut tx, &mut ty)
    }

    fn nearest_tile(&mut self, id: i32, other: i32) -> (i32, i32) {
        let (unit, other) =
            self.scene.saved_unit(id, |world, unit| (unit, crate::units::uu_cases::world_unit_in(world, other as u32)));
        let (mut x, mut y) = (0, 0);
        crate::units::eu_body::game::ee_units_eu_nearest_footprint_tile(unit, other, &mut x, &mut y);
        (x, y)
    }
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        self.scene.tile(x, y, crate::world::Tile::unit_snapshot).unwrap_or_default()
    }

    fn read(&mut self, op: ScenarioRead) -> i64 {
        use crate::scenario::{entry, object_reads, read_compose, unit_views, world_views};
        if matches!(op, ScenarioRead::ClassTileSize(_)) && self.scene.view.is_none() {
            return 0;
        }
        if let Some(value) = unit_views::read(self.scene, &mut |op| self.call_read(op), op) {
            return value;
        }
        if let Some(value) = world_views::read_from(self.scene, op, &|index| entry::host_object(self.scene, index)) {
            return value;
        }
        if let Some(value) = read_compose::compose::<G>(self.scene, op, self.ctx.host().difficulty) {
            return value;
        }
        if let Some(value) = object_reads::compose::<G>(self.scene, op) {
            return value;
        }
        self.call_read(op)
    }
    #[cfg(not(test))]
    fn players(&mut self, kind: i32, single: bool, result: i32, players: Option<&[i32]>, seed: u32) {
        crate::scenario::sm_capture_game::ee_scenario_cap_players::<G>(self.scene, kind, single, result, players, seed)
    }
    fn create_unit(&mut self, player: i32, unit_type: i32, create: bool, index: u32) {
        crate::scenario::placement_effects::create_unit(self, player, unit_type, (!create).then_some(index));
    }
    fn edit_object(&mut self, edit: ObjectEdit) {
        crate::scenario::entry::object_write::<G>(self.scene, self.ctx.host_mut().object, edit);
    }
    fn change_player(&mut self, player: i32, change: PlayerChange) {
        use crate::units::player_stats::{series, Tribute};
        let slot = i64::from(player);
        match change {
            PlayerChange::SetAttribute(attribute, mode, amount) => {
                crate::scenario::entry::ee_scenario_en_effect_set_player_attribute::<G>(
                    self.scene,
                    self.ctx.host_mut().effect,
                    player,
                    attribute,
                    mode,
                    amount,
                )
            }
            PlayerChange::PendingPopulation(id, amount) => {
                let source = crate::scenario::entry::opt_elem_id(self.ctx.host().effect);
                self.scene.owner().update(|world| {
                    let manager = crate::scenario::entry::current_manager_in(world).expect("live manager");
                    crate::scenario::read_compose::pending_population(
                        world.scenario_mut(),
                        manager,
                        source,
                        id,
                        amount,
                    );
                });
            }
            PlayerChange::AddTribute(direction, resource, amount) => {
                if let Some(handle) = self.scene.player(player as usize) {
                    Tribute { resource, amount }.record(handle, direction != 0);
                }
            }
            PlayerChange::StatisticAdd(index, value) => {
                if let Some(handle) = self.scene.player(player as usize) {
                    series(handle, index).raise(value);
                }
            }
            PlayerChange::StatisticSet(index, value) => {
                if let Some(handle) = self.scene.player(player as usize) {
                    series(handle, index).set(value);
                }
            }
            PlayerChange::Resource(index, cap) => {
                self.scene.update_player(slot, |p| p.saved.mResourceCaps[index] = cap);
            }
            PlayerChange::ShareBonus(bonus) => {
                self.scene.update_player(slot, |p| p.fields.mShareBonus = bonus);
            }
            PlayerChange::Variable(index, value) => {
                self.scene.update_player(slot, |p| p.saved.mScenarioVariables[index] = value);
            }
            PlayerChange::Tribute(index, value) => {
                self.scene.update_player(slot, |p| p.saved.mTributes[index] = value);
            }
            PlayerChange::MiningLimit(limit) => {
                self.scene.update_player(slot, |p| p.fields.mMiningLimit = limit);
            }
            PlayerChange::Difficulty(difficulty) => {
                self.scene.update_player(slot, |p| {
                    if let Some(cp) = p.computer.as_deref_mut() {
                        cp.fields.mDifficulty = difficulty as u32;
                    }
                });
            }
        }
    }
    fn tiles(&mut self, op: TileQuery) -> Vec<(i32, i32)> {
        if let TileQuery::Area(index) = op {
            use crate::scenario::{entry, lists::ScenarioElementKind};
            let Some(area) = entry::current_element(self.scene, ScenarioElementKind::Areas, index as u32 as usize)
            else {
                return Vec::new();
            };
            return entry::ee_scenario_en_area_tiles::<G>(self.scene, entry::elem_ptr(area))
                .into_iter()
                .map(|[x, y]| (x, y))
                .collect();
        }
        crate::scenario::object_reads::tiles(self.scene, op)
    }
    fn area_state(&mut self, index: u32) -> Option<(bool, bool)> {
        crate::scenario::entry::area_state(self.scene, index)
    }
    fn area_center(&mut self, index: u32) -> (i32, i32) {
        crate::scenario::entry::area_center::<G>(self.scene, index)
    }
    fn tile_height(&mut self, x: i32, y: i32) -> Option<f32> {
        self.scene.tile(x, y, crate::world::Tile::height)
    }
    fn flare_unit_tile(&mut self, id: u32) -> Option<(i32, i32)> {
        self.scene.saved_unit(id as i32, crate::scenario::world_views::flare_tile)
    }
    fn goal_load_tile(&mut self) -> [i32; 2] {
        let goal = self.ctx.run_state_mut().expect("effect run").mGoal;
        crate::units::load::load_unit_tile(goal)
    }
    fn camera_point(&mut self, start: bool, point: ee_base::math::types::Ge3DPoint) {
        self.ctx.run_state_mut().expect("effect run").set_camera_point(start, point);
    }
    fn can_favor(&mut self, slot: crate::scenario::effect_types::Favorite, class: i32) -> bool {
        self.scene.owner().inspect(|w| crate::scenario::world_views::can_favor(w, slot, class))
    }
    fn load_graphic(&mut self, index: u32) -> Option<(usize, crate::scenario::effect::GraphicKind)> {
        let (graphic, table) = G::load_graphic(index)?;
        Some((graphic, crate::scenario::world_views::graphic_kind(&table, graphic)))
    }
    fn unload_graphic(&mut self, graphic: usize) {
        G::unload_graphic(graphic)
    }
    fn weather(&mut self, graphic: usize, tiles: &[[i32; 2]]) {
        G::weather(tiles, graphic)
    }
    fn place_graphic(&mut self, graphic: usize, (x, y): (i32, i32)) {
        use crate::scenario::world_views::placement_point;
        let point = self
            .scene
            .tile(x, y, |tile| placement_point(x, y, tile.height(), tile.terrain_type()))
            .unwrap_or_else(|| placement_point(x, y, 0., 0));
        self.ctx.run_state_mut().expect("effect run").mPoint = point;
        G::placed(&point, graphic);
    }
    fn graphic_between(&mut self, graphic: usize, ids: [u32; 2]) {
        let units = self
            .scene
            .saved_unit(ids[0] as i32, |world, first| [first, crate::units::uu_cases::world_unit_in(world, ids[1])]);
        G::between(units, graphic)
    }
    fn graphic_on_unit(&mut self, graphic: usize, id: u32) {
        G::on_unit(self.scene.saved_unit(id as i32, |_, unit| unit), graphic)
    }
    fn effect_unit(&mut self, id: u32) -> Option<crate::scenario::effect::EffectUnit> {
        self.scene.effect_unit(id)
    }
    fn object(&mut self, index: i32) -> Option<crate::scenario::fields::EeScenarioObjectFields> {
        crate::scenario::entry::host_object(self.scene, index)
    }
}
