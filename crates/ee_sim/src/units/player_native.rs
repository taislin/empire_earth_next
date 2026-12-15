//! Player record and world operations. The body adapter handles game-owned
//! services separately so no simulation borrow crosses a game callback.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

/// `EEPlayer::RestartTowns` of player `p` in `owner`: every town's `UpdateNearWater`, the last first.
pub fn restart_towns_in(owner: &dyn crate::world::game_hooks::GameWorld, p: u64) {
    // UpdateNearWater changes only the flags on each town. Release the
    // roster before any geometry queries or captures.
    let towns = owner.inspect(|world| {
        super::player::with_player_in(world, p, |pl| pl.lists.as_deref().map(|l| l[PlayerList::Towns].clone()))
            .flatten()
            .expect("live player for mLists")
    });
    for t in towns.into_iter().rev() {
        if t != 0 {
            crate::cp::town_game::update_near_water_in(owner, t);
        }
    }
}

pub(super) fn refresh_town_in(owner: &dyn crate::world::game_hooks::GameWorld, town: u64) {
    crate::cp::town_game::refresh_patrol_group_in(owner, town);
}

pub(super) fn refresh_town(town: u64) {
    refresh_town_in(&crate::astar::world_view::RegisteredWorld, town);
}

pub(crate) use super::player::PlayerMutation;

/// Player operations which must resolve a linked record before writing it.
pub(super) enum PlayerEdit {
    LocalSelection(bool),
    Cloak { unit: u64, change: super::player_rest::CloakChange },
    WonderTimers { player: u64, change: super::player_rest::WonderChange },
    Detach { player: u64, unit: u64 },
    ResetRecord { player: u64 },
    ResetControls { player: u64 },
    Stance { player: u64, target: usize, stance: u32 },
    LoadStances { player: u64, enemies: [u32; 17], send_chat: [bool; 17] },
    OffMapReason { unit: u64, reason: i32 },
    RepairOffMap { player: u64 },
    Capacity { unit: u64, old: i32, target: super::player_units::Capacity },
    DepleteTree { unit: u64 },
    WonderTimer { unit: u64, add: bool },
    TerrainVisibility { player: u64 },
    ShareBonus { remove: bool },
    Kill { player: super::player_units::Roster, unit: u64, force: bool },
    Healed { player: u64, index: Option<usize> },
    Sight { unit: u64, value: Option<f32> },
}

impl PlayerMutation for PlayerEdit {
    type Output = Option<()>;
    fn apply_in(self, world: &mut crate::World) -> Option<()> {
        match self {
            Self::LocalSelection(local) => world.executing_local_selection = local,
            Self::Cloak { unit, change } => change.apply_in(world.units_mut(), unit),
            Self::WonderTimers { player, change } => change.update(world, player),
            Self::Detach { player, unit } => super::player_kind::detach_in(world, player, unit),
            Self::ResetRecord { player } => super::players::reset_record(world, player),
            Self::ResetControls { player } => {
                super::atc::initialize_player(world, player);
                let starting =
                    ee_data::tables::ee_data_world_entry(super::player_body::WORLD_STARTING_CITIZENS).mLongValue;
                let limit = ee_data::tables::ee_data_world_entry(super::player_body::WORLD_GATHERERS_MAX).mLongValue;
                let pl = world.player_by_handle_mut(player)?;
                super::player::reset_fields(&mut pl.fields, starting, limit);
                pl.objects.mHealedUnitSet = super::player_objects::UnitSetHandle::NONE;
            }
            Self::Stance { player, target, stance } => super::players::set_stance(world, player, target, stance),
            Self::LoadStances { player, enemies, send_chat } => {
                super::players::load_stances(world, player, enemies, send_chat)
            }
            Self::OffMapReason { unit, reason } => return super::player_lists::set_reason_in(world, unit, reason),
            Self::RepairOffMap { player } => return super::player_lists::repair_off_map(world, player),
            Self::Capacity { unit, old, target } => {
                let c = &mut super::rec::unit_mut_in(world, unit)?.complex;
                let value = match target {
                    super::player_units::Capacity::Flight(_) => &mut c.mFlightTime,
                    super::player_units::Capacity::Power(_) => &mut c.mPower,
                };
                *value = target.scale(*value, old);
            }
            Self::DepleteTree { unit } => {
                let amount = &mut super::rec::unit_mut_in(world, unit)?.unit.mResourceAmount;
                if *amount != 0 {
                    *amount = 0;
                }
            }
            Self::WonderTimer { unit, add } => {
                let t = if add { crate::world::WorldView::from_world(world)?.game_time() as u32 } else { 0 };
                super::rec::unit_mut_in(world, unit)?.complex.mCloaked = t;
            }
            Self::TerrainVisibility { player } => {
                // Use the published RTS map, which can be behind an editor test map.
                let handle = crate::world::WorldView::from_world(world)?.map()?.handle();
                let index = world.player_by_handle(player)?.raw_id() as usize;
                let map = world.map_by_handle_mut(handle)?;
                crate::units::player_body::copy_visibility(map, index);
            }
            Self::ShareBonus { remove } => {
                let view = crate::world::WorldView::from_world(world)?;
                let players = view.num_players() as usize;
                if players == 0 {
                    return Some(());
                }
                let limit = view.player_population_limit() as i32;
                let bonus = ee_data::tables::ee_data_world_entry(
                    ee_data::world_constants::EEWorldConstant::kWorldWonderPopulationBonus as u32,
                );
                crate::units::player_units::apply_share_bonus(
                    world,
                    players,
                    remove,
                    bonus.mFloatValue,
                    bonus.mFloatValue2,
                    limit,
                );
            }
            Self::Kill { player, unit, force } => {
                return crate::units::player_units::queue_kill_in(world, player, unit, force)
            }
            Self::Healed { player, index } => {
                let set = index.map_or(0, |i| crate::app::unit_sets::set_handle_in(world, i));
                world.player_by_handle_mut(player)?.objects.mHealedUnitSet =
                    crate::units::player_objects::UnitSetHandle::from_raw(set as usize);
            }
            Self::Sight { unit, value } => {
                let units = world.units_mut();
                let src = units.get_by_handle(unit)?;
                let cx = src.unit.mComplexUnit;
                if let Some(u) = cx.and_then(|id| units.get_mut(id)) {
                    u.complex.mSight = value.unwrap_or(0.0);
                }
            }
        }
        Some(())
    }
}

use super::patrol_group;
use super::player::{EeUnitsPlayerRefs, PlayerQuery};
use super::player_areas::{
    AreaKind,
    AreaKind::{Herd, Town},
    Areas,
};
use super::player_lists::PlayerList;
use crate::cp::{herd_game, town_game};

struct ReserveArea(AreaKind, u64, u64);
impl PlayerMutation for ReserveArea {
    type Output = Option<super::player_areas::Reservation>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        super::player_areas::reserve(world, self.0, self.1, self.2)
    }
}

impl AreaKind {
    fn list(self) -> PlayerList {
        match self {
            Town => PlayerList::Towns,
            Herd => PlayerList::Herds,
        }
    }
}

struct PatrolGroup(u64);
impl PlayerQuery for PatrolGroup {
    type Output = u64;
    fn read(self, w: &crate::World, _: u64) -> u64 {
        w.towns().get(self.0).and_then(|t| t.town.mPatrolGroup).map_or(0, crate::ids::PatrolGroupId::to_raw)
    }
}

/// Scan to the next patrol goal under one arena borrow, then release the
/// arena before asking the goal for its group or redirecting it.
struct NextPatrol(u64);
impl PlayerQuery for NextPatrol {
    type Output = Option<(u64, u64)>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let mut previous = self.0;
        loop {
            let u = super::player_units::next_unit_in(w, p, previous)?;
            if u == 0 {
                return None;
            }
            previous = u;
            let unit = crate::world::UnitView::from_world_handle(w, u)?;
            let Some(complex) = unit.complex_unit_in(w) else {
                continue;
            };
            let Some(goal) = complex.complex_fields().mGoalState else {
                continue;
            };
            if super::goal_obj::goal_kind_at_in(w, goal.to_raw() as usize) == 9 {
                return Some((u, goal.to_raw()));
            }
        }
    }
}
/// Player area operations bound to an explicit simulation [`GameWorld`](crate::world::game_hooks::GameWorld).
pub struct OwnedPlayerAreas<'a> {
    pub owner: &'a dyn crate::world::game_hooks::GameWorld,
    pub player: u64,
}

impl OwnedPlayerAreas<'_> {
    fn query<Q: PlayerQuery>(&self, q: Q) -> Q::Output {
        self.owner.inspect(|w| q.query_in(w, self.player))
    }
}

impl Areas for OwnedPlayerAreas<'_> {
    fn count(&self, kind: AreaKind) -> usize {
        self.owner.inspect(|w| {
            super::player::with_player_in(w, self.player, |pl| pl.lists.as_deref().map(|l| l[kind.list()].len()))
                .flatten()
                .expect("live player for mLists")
        })
    }
    fn at(&self, kind: AreaKind, index: usize) -> u64 {
        self.owner.inspect(|w| {
            super::player::with_player_in(w, self.player, |pl| {
                pl.lists.as_deref().map(|l| l[kind.list()].get(index).copied().unwrap_or(0))
            })
            .flatten()
            .expect("live player for mLists")
        })
    }
    fn town_unit(&self, unit: u64) -> bool {
        crate::cp::town_world::is_town_unit_in(self.owner, unit)
    }
    fn animal(&self, unit: u64) -> bool {
        crate::cp::herd_world::is_animal_on_map_in(self.owner, unit)
    }
    fn can_take(&self, kind: AreaKind, area: u64, unit: u64) -> bool {
        match kind {
            Town => town_game::can_take_in(self.owner, area, unit),
            Herd => herd_game::can_take_in(self.owner, area, unit, true),
        }
    }
    fn herd_has(&self, herd: u64, unit: u64) -> bool {
        herd_game::has_unit_in(self.owner, herd, unit)
    }
    fn add(&mut self, kind: AreaKind, area: u64, unit: u64) -> bool {
        match kind {
            Town => town_game::add_unit_in(self.owner, area, unit),
            Herd => herd_game::add_unit_in(self.owner, area, unit),
        }
    }
    fn remove(&mut self, kind: AreaKind, area: u64, unit: u64) {
        match kind {
            Town => {
                town_game::remove_unit_in(self.owner, area, unit);
            }
            Herd => {
                herd_game::remove_unit_in(self.owner, area, unit);
            }
        }
    }
    fn choose_herd(&mut self, unit: u64, candidates: &[u64]) -> u64 {
        let Some((holder, random)) = self.owner.inspect(|w| {
            let h = super::player_units::UnitQuery::Unit(unit).resolve(w)?;
            let holder =
                crate::world::UnitView::from_world_handle(w, h).map_or(0, |u| w.units().handle_of_opt(u.holder_id()));
            Some((holder, w.shared.random.clone()))
        }) else {
            return candidates.first().copied().unwrap_or(0);
        };
        super::player_areas::select_herd(
            candidates,
            holder,
            |herd, member| herd_game::has_unit_in(self.owner, herd, member),
            |hi| random.generate_int(0, hi),
        )
    }
    fn tiles(&self, area: u64) -> i32 {
        self.owner.inspect(|w| {
            crate::astar::objects::area_ref_in(w.areas(), w.towns(), area).map_or(0, |a| a.tiles.set.size() as i32)
        })
    }
    fn town_contains(&self, town: u64, (x, y): (i32, i32)) -> bool {
        self.owner
            .inspect(|w| crate::astar::cm_host::contains_in(w, town, crate::astar::continent_grid::EePoint { x, y }))
    }
    fn area_tile(&mut self, unit: u64) -> (i32, i32) {
        let (x, y) = super::unit_calls::game::area_tile(unit, true, 1);
        (x as i32, y as i32)
    }
    fn assignment_tile(&self, unit: u64) -> (i32, i32) {
        self.owner
            .inspect(|w| {
                let h = super::player_units::UnitQuery::Unit(unit).resolve(w)?;
                let u = crate::world::UnitView::from_world_handle(w, h)?;
                let building = u.complex_unit_in(w)?;
                Some(super::player_areas::assignment_tile(
                    (u.rts_fields().mTileX, u.rts_fields().mTileY),
                    building.rts_fields().mTileX,
                    building.complex_fields().mLastMapPosition,
                ))
            })
            .unwrap_or_default()
    }
    fn create(&mut self, kind: AreaKind, unit: u64) -> u64 {
        use super::player_areas::Reservation;
        // Construct empty towns in the reservation. Herd creation can reenter
        // the simulation and must wait until the borrow has ended.
        let player = self.player;
        let reservation = self.owner.update(|w| ReserveArea(kind, player, unit).apply_in(w));
        match reservation {
            Some(Reservation::Herd { animal, id }) => herd_game::new_herd_in(self.owner, player, (animal, id)),
            Some(Reservation::Town(handle)) => handle,
            None => 0,
        }
    }
    fn publish(&mut self, area: u64) {
        crate::astar::cm_passes::register_player_area_in(self.owner, area);
    }
    fn append(&mut self, kind: AreaKind, area: u64) {
        let list = kind.list();
        self.owner.update(|w| {
            super::player::with_player_mut_in(w, self.player, |pl| pl.lists.as_deref_mut().map(|l| l[list].push(area)))
                .flatten()
                .expect("live player for mLists");
        });
    }
    fn unregister(&mut self, area: u64) {
        crate::astar::cm_passes::unregister_player_area_in(self.owner, area);
    }
    fn erase(&mut self, kind: AreaKind, index: usize) {
        let list = kind.list();
        self.owner.update(|w| {
            super::player::with_player_mut_in(w, self.player, |pl| {
                pl.lists.as_deref_mut().map(|l| {
                    if index < l[list].len() {
                        l[list].remove(index);
                    }
                })
            })
            .flatten()
            .expect("live player for mLists");
        });
    }
    fn delete(&mut self, kind: AreaKind, area: u64) {
        match kind {
            Town => town_game::delete_town_in(self.owner, area),
            Herd => herd_game::delete_herd_in(self.owner, area),
        }
    }
    fn merge_members(&mut self, town: u64, old: u64) {
        town_game::merge_in(self.owner, town, old);
    }
    fn group(&self, town: u64) -> u64 {
        self.query(PatrolGroup(town))
    }
    fn refresh(&mut self, town: u64) {
        refresh_town_in(self.owner, town);
    }
    fn last_point(&self, group: u64) -> u64 {
        struct LastPoint(u64);
        impl PlayerQuery for LastPoint {
            type Output = u64;
            fn read(self, w: &crate::World, _: u64) -> u64 {
                patrol_group::last_in(w.patrol_groups(), self.0)
            }
        }
        self.query(LastPoint(group))
    }
    fn remove_point(&mut self, group: u64, point: u64) {
        patrol_group::game_remove(group, point);
    }
    fn unpatrol(&mut self, point: u64) {
        super::cu_world::set_patrol_group(&mut super::cu_body::game::Game::default(), point, 0);
    }
    fn kill(&mut self, point: u64) {
        super::unit_calls::game::kill(point, true, false, false);
    }
    fn queue_kill(&mut self, point: u64) {
        let _ = self.owner.update(|w| {
            super::player_units::queue_kill_in(w, crate::units::player_units::Roster::OwnerOf(point), point, false)
        });
    }
    fn retain(&mut self, group: u64) {
        patrol_group::reference(group);
    }
    fn release(&mut self, group: u64) {
        patrol_group::game_dereference(group);
    }
    fn next_patrol(&self, previous: u64) -> Option<(u64, u64)> {
        self.query(NextPatrol(previous))
    }
    fn patrol_group(&self, goal: u64) -> u64 {
        super::goal_obj::invoke_in(self.owner, goal, super::rust_goal::GoalAction::PatrolGroup, (0, 0)) as u64
    }
    fn set_patrol(&mut self, goal: u64, group: u64) {
        super::goal_obj::invoke_in(self.owner, goal, super::rust_goal::GoalAction::PatrolSetGroup, (group, 0));
    }
}

impl EeUnitsPlayerRefs {
    fn registered_areas(&self) -> OwnedPlayerAreas<'static> {
        OwnedPlayerAreas { owner: &crate::astar::world_view::RegisteredWorld, player: self.player as u64 }
    }
}

impl Areas for EeUnitsPlayerRefs {
    fn count(&self, kind: AreaKind) -> usize {
        self.registered_areas().count(kind)
    }
    fn at(&self, kind: AreaKind, index: usize) -> u64 {
        self.registered_areas().at(kind, index)
    }
    fn town_unit(&self, unit: u64) -> bool {
        self.registered_areas().town_unit(unit)
    }
    fn animal(&self, unit: u64) -> bool {
        self.registered_areas().animal(unit)
    }
    fn can_take(&self, kind: AreaKind, area: u64, unit: u64) -> bool {
        self.registered_areas().can_take(kind, area, unit)
    }
    fn herd_has(&self, herd: u64, unit: u64) -> bool {
        self.registered_areas().herd_has(herd, unit)
    }
    fn add(&mut self, kind: AreaKind, area: u64, unit: u64) -> bool {
        self.registered_areas().add(kind, area, unit)
    }
    fn remove(&mut self, kind: AreaKind, area: u64, unit: u64) {
        self.registered_areas().remove(kind, area, unit)
    }
    fn choose_herd(&mut self, unit: u64, candidates: &[u64]) -> u64 {
        self.registered_areas().choose_herd(unit, candidates)
    }
    fn tiles(&self, area: u64) -> i32 {
        self.registered_areas().tiles(area)
    }
    fn town_contains(&self, town: u64, tile: (i32, i32)) -> bool {
        self.registered_areas().town_contains(town, tile)
    }
    fn area_tile(&mut self, unit: u64) -> (i32, i32) {
        self.registered_areas().area_tile(unit)
    }
    fn assignment_tile(&self, unit: u64) -> (i32, i32) {
        self.registered_areas().assignment_tile(unit)
    }
    fn create(&mut self, kind: AreaKind, unit: u64) -> u64 {
        self.registered_areas().create(kind, unit)
    }
    fn publish(&mut self, area: u64) {
        self.registered_areas().publish(area)
    }
    fn append(&mut self, kind: AreaKind, area: u64) {
        self.registered_areas().append(kind, area)
    }
    fn unregister(&mut self, area: u64) {
        self.registered_areas().unregister(area)
    }
    fn erase(&mut self, kind: AreaKind, index: usize) {
        self.registered_areas().erase(kind, index)
    }
    fn delete(&mut self, kind: AreaKind, area: u64) {
        self.registered_areas().delete(kind, area)
    }
    fn merge_members(&mut self, town: u64, old: u64) {
        self.registered_areas().merge_members(town, old)
    }
    fn group(&self, town: u64) -> u64 {
        self.registered_areas().group(town)
    }
    fn refresh(&mut self, town: u64) {
        self.registered_areas().refresh(town)
    }
    fn last_point(&self, group: u64) -> u64 {
        self.registered_areas().last_point(group)
    }
    fn remove_point(&mut self, group: u64, point: u64) {
        self.registered_areas().remove_point(group, point)
    }
    fn unpatrol(&mut self, point: u64) {
        self.registered_areas().unpatrol(point)
    }
    fn kill(&mut self, point: u64) {
        self.registered_areas().kill(point)
    }
    fn queue_kill(&mut self, point: u64) {
        self.registered_areas().queue_kill(point)
    }
    fn retain(&mut self, group: u64) {
        self.registered_areas().retain(group)
    }
    fn release(&mut self, group: u64) {
        self.registered_areas().release(group)
    }
    fn next_patrol(&self, previous: u64) -> Option<(u64, u64)> {
        self.registered_areas().next_patrol(previous)
    }
    fn patrol_group(&self, goal: u64) -> u64 {
        self.registered_areas().patrol_group(goal)
    }
    fn set_patrol(&mut self, goal: u64, group: u64) {
        self.registered_areas().set_patrol(goal, group)
    }
}
