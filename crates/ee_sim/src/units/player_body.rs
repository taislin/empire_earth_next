//! `EEPlayer`'s bodies over its C++ members (the groups lane, round 2; were EEPlayer.cpp): the destructor, `Reset`,
//! `Clear`, `RepairPointers`, `ExecuteSelectionMessage`, `SetSelectedViewedUnit`, `UnitsSwapped`,
//! `UnselectAllUnits`, `ClearSavedGroup`, `RestorePatrols`, `KillStrandedUnits`, the player effects' and the loaded
//! media's loads and unloads. Group and selection operations share their original sequencing with
//! the other player actions exposed by [`PlayerBodyHost`].

use crate::units::group_obj::{self as go, GroupRecords, G};
use crate::units::player_lists::{ListOp, PlayerList};
use crate::units::selection::{self as sel, SelectionHost};
use crate::world::group::GroupKind;

/// `kActionMoveToNextPatrolPoint`
const ACTION_MOVE_TO_NEXT_PATROL_POINT: i32 = 8013;
/// `kWorldStartingCitizensDefault`, `kWorldGatherersPerResourceMax` (the world table's rows)
pub(super) const WORLD_STARTING_CITIZENS: u32 = 48;
pub(super) const WORLD_GATHERERS_MAX: u32 = 22;
/// the effects every player loads (`sPlayerEffects`, 0x4429c0)
const PLAYER_EFFECTS: [i64; 3] = [271, 274, 275];
/// `kTechTownCenter`, `kTechSettlement`, `kTechCapitol`
const TECH_TOWN_CENTER: i64 = 1025;
const TECH_SETTLEMENT: i64 = 1028;
const TECH_CAPITOL: i64 = 1053;
/// `kUnitTypeFarm`
const TYPE_FARM: i64 = 0x2a;
const OK: i32 = 0;
#[cfg(not(test))]
const OFF_MAP: i32 = -10000;

/// Player lifecycle and gameplay operations beyond groups and selection.
pub trait PlayerBodyHost: SelectionHost {
    type MediaOwner;
    fn delete_town(&mut self, town: u64);
    fn delete_herd(&mut self, herd: u64);
    fn retain_view(&mut self, unit: u64);
    fn release_held_unit(&mut self, unit: u64);
    fn set_viewed(&mut self, player: u64, unit: u64);
    fn reset_groups(&mut self, player: u64);
    fn begin_selection_message(&mut self, player: u64) -> (u64, u64);
    fn end_selection_message(&mut self, player: u64, group: u64) -> u64;
    fn selected_viewed(&mut self, player: u64) -> u64;
    fn set_selected_viewed(&mut self, player: u64, unit: u64);
    fn next_complex(&mut self, player: u64, previous: u64) -> u64;
    fn unbuilt_wall(&mut self, unit: u64) -> bool;
    fn unregister_doppelgangers(&mut self, player: u64);
    fn clear_events(&mut self, player: u64, owned: bool);
    fn unit_class_count(&mut self) -> usize;
    fn create_upgrade(&mut self, player: u64, index: usize);
    fn destroy_upgrade(&mut self, player: u64, index: usize);
    fn upgrades_clear(&mut self, player: u64);
    type TreeGame;
    fn create_tech_tree(&mut self, player: u64, game: Self::TreeGame);
    fn tech_copy(&mut self, player: u64);
    fn tech_delete(&mut self, player: u64);
    fn tech_null(&mut self, player: u64);
    fn reset_controls(&mut self, player: u64);
    fn atc_delete(&mut self, player: u64, index: usize);
    fn atc_repair(&mut self, player: u64, index: usize) -> i32;
    fn world_long(&mut self, row: u32) -> i32;
    fn graphic_effect(&mut self, assets: &Self::MediaOwner, id: i64) -> u64;
    fn media_load(&mut self, assets: &Self::MediaOwner, media: u64);
    fn media_unload(&mut self, assets: &Self::MediaOwner, media: u64);
    fn rts_repair(&mut self, player: u64, version: (u32, u32));
    fn make_saved_towns(&mut self, player: u64) -> bool;
    fn apply_saved_towns(&mut self, player: u64);
    fn next_player_unit(&mut self, player: u64, previous: u64) -> u64;
    fn has_live_state(&mut self, version: (u32, u32)) -> bool;
    fn add_to_town(&mut self, player: u64, unit: u64);
    fn has_civ_points(&mut self, player: u64) -> bool;
    fn recount_population(&mut self, player: u64);
    fn recount_heroes(&mut self, player: u64);
    fn herd_repair(&mut self, herd: u64, version: (u32, u32));
    fn register_herds(&mut self, player: u64);
    fn events_repair(&mut self, player: u64, version: (u32, u32)) -> i32;
    fn requeue(&mut self, player: u64);
    fn capitols(&mut self, player: u64) -> i32;
    fn tech_obsolete(&mut self, player: u64, tech: i64) -> bool;
    fn allow_tech(&mut self, player: u64, tech: i64, allowed: bool);
    fn town_refresh(&mut self, town: u64);
    fn media_batch(&mut self, player: u64) -> (Self::MediaOwner, usize);
    fn repatrol_unit(&mut self, player: u64, index: usize) -> Option<u64>;
    fn nearest_town(&mut self, unit: u64) -> u64;
    fn repatrol_point(&mut self, town: u64, unit: u64) -> Option<(u64, u64)>;
    fn new_patrol_goal(&mut self, point: u64, patrol: u64) -> u64;
    fn keep_mobile(&mut self, group: u64);
    fn plan_patrol(&mut self, group: u64);
    fn kill_stranded(&mut self, unit: u64);
    fn kill_unit(&mut self, player: u64, unit: u64);
    fn unpatrolled_town(&mut self, player: u64, index: usize) -> Option<u64>;
    fn restore_off_map(&mut self, player: u64, unit: u64);
    fn line_of_sight(&mut self, unit: u64) -> f32;
    fn complex_sight_off(&mut self, unit: u64);
    fn set_sight(&mut self, unit: u64, value: f32);
    fn sight_zero(&mut self, unit: u64);
    fn sight_on(&mut self, unit: u64);
    fn is_local(&mut self, player: u64) -> bool;
    fn waterless(&mut self, player: u64) -> bool;
    fn excludes_space_docks(&mut self, player: u64) -> bool;
    fn has_camouflage(&mut self, player: u64) -> bool;
    fn apply_camouflage(&mut self, player: u64, on: bool);
    fn unit_tile(&mut self, unit: u64) -> (i32, i32);
    fn class_stats(&mut self, player: u64, class: i64) -> u64;
    fn terrain_mask(&mut self, stats: u64) -> u32;
    fn team_of(&mut self, player: u64, id: u32) -> usize;
    fn button_loads(&mut self, stats: u64) -> i32;
    fn is_human(&mut self, player: u64) -> bool;
    fn button_release(&mut self, button: u64);
    fn button_acquire(&mut self, button: u64);
    fn refresh_visibility(&mut self, player: u64);
    fn record_damage(&mut self, player: u64, damage: (usize, i32));
    fn is_enemy_attacker(&mut self, player: u64, from: usize) -> bool;
    fn set_combat(&mut self, player: u64, state: i64);
    fn bind_tree_and_reset_economy(&mut self, player: u64);
    fn last_unit(&mut self, player: u64) -> u64;
    fn complex_of(&mut self, unit: u64) -> u64;
    fn replace_complex(&mut self, unit: u64, swaps: &[(u64, u64)]);
    fn replace_air_traffic(&mut self, player: u64, swaps: &[(u64, u64)]);
    fn reset_record(&mut self, player: u64);
    fn reset_trade_and_buildings(&mut self, player: u64) -> Self::MediaOwner;
    /// the player's lists (player_lists.rs): one operation; length, entry, cleared (released)
    fn list_op(&mut self, player: u64, list: PlayerList, op: ListOp) -> u64;
    fn list_len(&mut self, player: u64, list: PlayerList) -> usize {
        self.list_op(player, list, ListOp::Len) as usize
    }
    fn list_at(&mut self, player: u64, list: PlayerList, i: usize) -> u64 {
        self.list_op(player, list, ListOp::At(i))
    }
    fn list_clear(&mut self, player: u64, list: PlayerList, release: bool) {
        self.list_op(player, list, ListOp::Clear(release));
    }
    /// Replace the saved point IDs of an owned patrol.
    fn patrol_repair(&mut self, group: u64);
    fn clear_off_map(&mut self, player: u64);
    fn repair_off_map(&mut self, player: u64);
    /// `AdoptTownPatrol(town)` (player_rest.rs): whether it took a patrol
    fn adopt_town_patrol(&mut self, player: u64, town: u64) -> bool;
}

fn set_viewed<H: PlayerBodyHost>(h: &mut H, p: u64, unit: u64) {
    h.set_viewed(p, unit);
}

/// `this->mViewedUnit` dereferenced and cleared (the destructor's, `Reset`'s, `Clear`'s).
fn drop_viewed<H: PlayerBodyHost>(h: &mut H, p: u64) {
    let v = h.viewed_unit(p);
    if v != 0 {
        h.release_held_unit(v);
        set_viewed(h, p, 0);
    }
}

/// `SetSelectedViewedUnit(unit)`: the reference moves.
pub fn set_selected_viewed_unit<H: PlayerBodyHost>(h: &mut H, p: u64, unit: u64) {
    let old = h.selected_viewed(p);
    if old != 0 {
        h.release_held_unit(old);
    }
    h.set_selected_viewed(p, unit);
    if unit != 0 {
        h.retain_view(unit);
    }
}

/// The server temporarily makes the network selection active. Keep the
/// viewed unit alive while the caller releases the guard and runs the message.
fn begin_selection(world: &mut crate::World, player: u64) -> (u64, u64) {
    let (unit, active) = world
        .player_by_handle(player)
        .map(|pl| (pl.objects.mViewedUnit.raw() as u64, pl.objects.mActiveGroup.raw() as u64))
        .unwrap_or_default();
    if let Some(id) = world.units().id_of_handle(unit) {
        world.units_mut().add_holder(id);
    }
    if let Some(pl) = world.player_by_handle_mut(player) {
        pl.objects.mActiveGroup = pl.objects.mSelectedGroup;
    }
    world.executing_local_selection = true;
    (unit, active)
}

fn end_selection(world: &mut crate::World, player: u64, group: u64) -> u64 {
    world.executing_local_selection = false;
    let Some(pl) = world.player_by_handle_mut(player) else { return 0 };
    pl.objects.mSelectedGroup = pl.objects.mActiveGroup;
    pl.objects.mActiveGroup = crate::units::player_objects::SelectedGroupHandle::from_raw(group as usize);
    pl.objects.mViewedUnit.raw() as u64
}

/// `ExecuteSelectionMessage(message)`: the message runs on the network selection (swapped in as the active one,
/// the local selection flag up); the viewed unit is kept across it.
pub fn execute_selection_message<H: PlayerBodyHost>(h: &mut H, p: u64, execute: impl FnOnce(&mut H)) {
    let (unit, group) = h.begin_selection_message(p);
    execute(h);
    let viewed = h.end_selection_message(p, group);
    set_selected_viewed_unit(h, p, viewed);
    sel::update_selection(h, p, unit, false);
    if unit != 0 {
        h.release_held_unit(unit);
    }
}

/// `UnitsSwapped(swaps)`: every complex unit and air traffic controller replaces the old units by the new ones; each
/// (old, new) pair (both there) moves out of the selection and the hot-key groups (the new unit in when it is of
/// the old one's player), the interface is told for the local player, an unbuilt wall becomes a construction site
/// and a wonder is replaced.
pub fn units_swapped<H: PlayerBodyHost>(h: &mut H, p: u64, swaps: &[(u64, u64)]) {
    let group = h.player_selection(p).active as G;
    let mut u = h.next_complex(p, 0);
    while u != 0 {
        h.replace_complex(u, swaps);
        u = h.next_complex(p, u);
    }
    h.replace_air_traffic(p, swaps);
    for &(old, new) in swaps {
        if old == 0 || new == 0 {
            continue;
        }
        let same_player = h.unit(old).player == h.unit(new).player;
        if h.inspect(|w, _| go::contains(w, group, old)) {
            go::remove_unit(h, group, old);
            if same_player {
                go::add(h, group, new);
            }
            let groups = h.player_selection(p);
            let (selected, active) = (groups.selected as G, groups.active as G);
            go::copy_selection(h, selected, active);
        }
        for i in 0..20 {
            let g = h.player_group(p, i) as G;
            if !h.inspect(|w, _| go::contains(w, g, old)) {
                continue;
            }
            go::remove_unit(h, g, old);
            if same_player {
                go::add(h, g, new);
            }
        }
        if let Some(owner) = h.selection_owner(p) {
            h.post_selection(&owner);
        }
        if h.unbuilt_wall(new) {
            add_construction_site(h, p, new);
        }
        h.list_op(p, PlayerList::Wonders, ListOp::Replace(old, new));
    }
}

/// `AddConstructionSite(unit)`: into the construction sites (referenced) unless they hold it.
pub fn add_construction_site<H: PlayerBodyHost>(h: &mut H, p: u64, unit: u64) {
    if h.list_op(p, PlayerList::Sites, ListOp::Has(unit)) == 0 {
        h.list_op(p, PlayerList::Sites, ListOp::Add(unit));
    }
}

/// `UnselectAllUnits()`: no viewed unit, the selection emptied.
pub fn unselect_all_units<H: PlayerBodyHost>(h: &mut H, p: u64) {
    sel::update_selection(h, p, 0, true);
    let g = h.player_selection(p).active as G;
    go::clear(h, g);
}

/// `ClearSavedGroup(index)`: the hot-key group emptied, the interface told (index + 1).
pub fn clear_saved_group<H: PlayerBodyHost>(h: &mut H, p: u64, index: i32) {
    let g = h.player_group(p, index as i64) as G;
    go::clear_saved_button(h, g, index + 1);
}

/// `LoadPlayerEffects()`: the three effects loaded and recorded as the player's media.
fn load_player_effects<H: PlayerBodyHost>(h: &mut H, p: u64, assets: &H::MediaOwner) {
    for id in PLAYER_EFFECTS {
        let media = h.graphic_effect(assets, id);
        if media == 0 {
            continue;
        }
        h.media_load(assets, media);
        h.list_op(p, PlayerList::Media, ListOp::Add(media));
    }
}

/// `UnloadPlayerEffects()`: the effects the player's media holds, unloaded.
#[cfg(not(test))]
fn unload_player_effects<H: PlayerBodyHost>(h: &mut H, p: u64, assets: &H::MediaOwner) {
    for id in PLAYER_EFFECTS {
        let media = h.graphic_effect(assets, id);
        if media == 0 {
            continue;
        }
        if h.list_op(p, PlayerList::Media, ListOp::Remove(media)) != 0 {
            h.media_unload(assets, media);
        }
    }
}

/// `UnloadAllMedia()`: the player's media unloaded, the last first; the list emptied.
pub fn unload_all_media<H: PlayerBodyHost>(h: &mut H, p: u64) -> H::MediaOwner {
    let (assets, count) = h.media_batch(p);
    for i in (0..count).rev() {
        let media = h.list_at(p, PlayerList::Media, i);
        if media != 0 {
            h.media_unload(&assets, media);
        }
    }
    h.list_clear(p, PlayerList::Media, false);
    assets
}

/// `KillStrandedUnits()`: each stranded unit (the last first) killed, taken from the player and released; the list
/// emptied.
pub fn kill_stranded_units<H: PlayerBodyHost>(h: &mut H, p: u64) {
    for i in (0..h.list_len(p, PlayerList::Stranded)).rev() {
        let unit = h.list_at(p, PlayerList::Stranded, i);
        if unit == 0 {
            continue;
        }
        h.kill_stranded(unit);
        h.kill_unit(p, unit);
        h.release_held_unit(unit);
    }
    h.list_clear(p, PlayerList::Stranded, false);
}

fn repatrol_unit(world: &crate::World, player: u64, index: usize) -> Option<u64> {
    let lists = world.player_by_handle(player)?.lists.as_deref()?;
    let &unit = lists[PlayerList::Repatrol].get(index)?;
    (!world.units().get_by_handle(unit)?.complex.mIsDisabled).then_some(unit)
}

/// The nearest-town search may enter the simulation. Resolve the route,
/// geometry and the selected point's own patrol after the search returns.
fn repatrol_point(world: &crate::World, town: u64, unit: u64) -> Option<(u64, u64)> {
    let id = world.towns().get(town)?.town.mPatrolGroup?;
    let route = world.patrol_groups().get(id)?;
    let units = world.units();
    let member = &units.get_by_handle(unit)?.rts;
    let point = route.closest(units, [member.mTileX, member.mTileY]);
    let group = units.get_by_handle(point)?.complex.mPatrolGroup?;
    Some((point, group.to_raw()))
}

/// `RestorePatrols()`: each enabled unit waiting to repatrol (the last first) goes to the nearest point of its
/// nearest town's patrol in a new group; the list emptied (released).
pub fn restore_patrols<H: PlayerBodyHost>(h: &mut H, p: u64) {
    for i in (0..h.list_len(p, PlayerList::Repatrol)).rev() {
        let Some(unit) = h.repatrol_unit(p, i) else { continue };
        let town = h.nearest_town(unit);
        if town == 0 {
            continue;
        }
        let Some((point, point_patrol)) = h.repatrol_point(town, unit) else { continue };
        let g = go::new(h, GroupKind::Active, p, 0);
        // SAFETY (below): the new live group
        go::add(h, g, unit);
        h.player_groups_push(p, go::GroupList::Pending, g as u64);
        h.keep_mobile(g as u64);
        let goal = h.new_patrol_goal(point, point_patrol);
        go::clear_goal(h, g);
        go::order_goal(h, g, goal, false, Some(ACTION_MOVE_TO_NEXT_PATROL_POINT));
        h.plan_patrol(g as u64);
    }
    h.list_clear(p, PlayerList::Repatrol, true);
}

/// `Reset()`: new selections and hot-key groups, the running groups released, the record reset, the statistics
/// cleared, an upgrade per unit class, the tech tree copied from the game's, the air traffic, the fields and the
/// events reset, the player effects loaded.
pub fn reset<H: PlayerBodyHost>(h: &mut H, p: u64, game: H::TreeGame) {
    h.reset_groups(p);
    go::release_running(h, p);
    go::clear_selections(h, p);
    drop_viewed(h, p);
    h.reset_record(p);
    for c in 0..h.unit_class_count() {
        h.create_upgrade(p, c);
    }
    h.create_tech_tree(p, game);
    h.tech_copy(p);
    h.reset_controls(p);
    h.clear_events(p, true);
    let assets = h.reset_trade_and_buildings(p);
    load_player_effects(h, p, &assets);
}

/// The towns' (`towns`) or the herds' `EEDeletePointers`: each area deleted in order, then the list cleared.
fn delete_areas<H: PlayerBodyHost>(h: &mut H, p: u64, towns: bool) {
    let list = if towns { PlayerList::Towns } else { PlayerList::Herds };
    for i in 0..h.list_len(p, list) {
        let area = h.list_at(p, list, i);
        if towns {
            h.delete_town(area);
        } else {
            h.delete_herd(area);
        }
    }
    h.list_clear(p, list, false);
}

/// The private lists, the towns, the herds, the off-map records and the patrols dropped (the destructor's and
/// `Clear`'s middle; `destroying`: the destructor's order, the repatrol list after the towns).
fn drop_areas<H: PlayerBodyHost>(h: &mut H, p: u64, destroying: bool) {
    delete_areas(h, p, true);
    if destroying {
        h.list_clear(p, PlayerList::Repatrol, true);
        delete_areas(h, p, false);
    } else {
        delete_areas(h, p, false);
        h.list_clear(p, PlayerList::Repatrol, true);
    }
    h.clear_off_map(p);
    h.list_clear(p, PlayerList::Patrols, true);
}

/// `~EEPlayer()`: the groups, the construction sites, the viewed units, the doppelgangers, the media, the tech tree,
/// the air traffic, the upgrades, the areas, the containers, the effects and the Rust objects released.
#[cfg(not(test))]
fn release_resources<H: PlayerBodyHost>(h: &mut H, p: u64) {
    go::release_running(h, p);
    h.clear_events(p, false);
    go::release_others(h, p);
    h.list_clear(p, PlayerList::Sites, true);
    drop_viewed(h, p);
    let sv = h.selected_viewed(p);
    if sv != 0 {
        h.release_held_unit(sv);
        h.set_selected_viewed(p, 0);
    }
    h.unregister_doppelgangers(p);
    let assets = unload_all_media(h, p);
    h.tech_delete(p);
    h.tech_null(p);
    for a in 0..4 {
        h.atc_delete(p, a);
    }
    for c in 0..h.unit_class_count() {
        h.destroy_upgrade(p, c);
    }
    h.upgrades_clear(p);
    drop_areas(h, p, true);
    h.list_clear(p, PlayerList::Wonders, true);
    h.list_clear(p, PlayerList::Sites, true);
    unload_player_effects(h, p, &assets);
}

/// `Clear()`: the doppelgangers, the running groups, the selection and hot-key groups, the viewed unit, the events,
/// the areas and the patrols, then `RTSPlayer::Clear`.
pub fn clear<H: PlayerBodyHost>(h: &mut H, p: u64) {
    h.unregister_doppelgangers(p);
    go::release_running(h, p);
    go::clear_selections(h, p);
    drop_viewed(h, p);
    h.clear_events(p, true);
    drop_areas(h, p, false);
}

/// The player's units from `mFirstUnit` by `mNext`, each `mNext` read after `f` ran on the unit.
fn each_unit<H: PlayerBodyHost>(h: &mut H, p: u64, mut f: impl FnMut(&mut H, u64)) {
    let mut u = h.next_player_unit(p, 0);
    while u != 0 {
        f(h, u);
        u = h.next_player_unit(p, u);
    }
}

/// The load pass performs the HUD operation between restoring towns and sites.
/// No player or world borrow crosses that boundary.
#[must_use = "finish restoring the player's sites, groups, events and technologies"]
pub struct PlayerRepair {
    player: u64,
    version: (u32, u32),
    air_traffic: i32,
    blink: bool,
}

/// Rebuild the base player, patrols, air traffic and towns after applying civilization effects.
pub fn begin_repair<H: PlayerBodyHost>(h: &mut H, p: u64, version: (u32, u32)) -> PlayerRepair {
    let mut result: i32 = OK;
    h.rts_repair(p, version);
    let mut i = 0;
    while i < h.list_len(p, PlayerList::Patrols) {
        let g = h.list_at(p, PlayerList::Patrols, i);
        h.patrol_repair(g);
        i += 1;
    }
    for a in 0..4 {
        result = h.atc_repair(p, a);
    }
    h.list_clear(p, PlayerList::LoadedIds, false);
    if h.player_id(p) >= 1 && !h.make_saved_towns(p) {
        let live = h.has_live_state(version);
        each_unit(h, p, |h, u| {
            let v = h.unit(u);
            if v.complex != 0 && !(live && v.land_building && !v.built && v.unit_type != TYPE_FARM) {
                h.add_to_town(p, v.complex);
            }
        });
    }
    PlayerRepair { player: p, version, air_traffic: result, blink: h.has_civ_points(p) }
}

impl PlayerRepair {
    pub fn needs_blink(&self) -> bool {
        self.blink
    }

    /// The blink result replaces the last air traffic result when present.
    /// That status gates active selection repair. The event result is returned.
    pub fn finish<H: PlayerBodyHost>(self, h: &mut H, blink_result: Option<i32>) -> i32 {
        debug_assert_eq!(self.blink, blink_result.is_some());
        let p = self.player;
        let version = self.version;
        let (first, second) = version;
        let mut result = blink_result.unwrap_or(self.air_traffic);
        for (list, container) in
            [(PlayerList::SiteIds, PlayerList::Sites), (PlayerList::WonderIds, PlayerList::Wonders)]
        {
            let mut j = 0;
            while j < h.list_len(p, list) {
                let id = h.list_at(p, list, j);
                let placed = h.inspect(|_, records| {
                    let unit = records.member_by_id(id as u32);
                    if unit == 0 {
                        return None;
                    }
                    let value = records.snapshot(unit);
                    value.has_tile_node.then_some(value.complex)
                });
                if let Some(complex) = placed {
                    h.list_op(p, container, ListOp::Add(complex));
                }
                j += 1;
            }
            h.list_clear(p, list, false);
        }
        h.recount_population(p);
        if result == OK {
            let g = h.player_selection(p).active as G;
            go::repair_pointers(h, g);
        }
        for i in 0..20 {
            let g = h.player_group(p, i) as G;
            go::repair_pointers(h, g);
        }
        let mut i = 0;
        while i < h.list_len(p, PlayerList::Herds) {
            let herd = h.list_at(p, PlayerList::Herds, i);
            h.herd_repair(herd, version);
            i += 1;
        }
        h.register_herds(p);
        result = h.events_repair(p, version);
        h.requeue(p);
        let groups = h.player_selection(p);
        let (selected, active) = (groups.selected as G, groups.active as G);
        go::copy_selection(h, selected, active);
        let capitols = h.capitols(p);
        h.allow_tech(p, TECH_CAPITOL, capitols == 0);
        if h.tech_obsolete(p, TECH_SETTLEMENT) {
            let capitols = h.capitols(p);
            h.allow_tech(p, TECH_TOWN_CENTER, capitols > 0);
        } else {
            let capitols = h.capitols(p);
            h.allow_tech(p, TECH_SETTLEMENT, capitols > 0);
            h.allow_tech(p, TECH_TOWN_CENTER, false);
        }
        h.apply_saved_towns(p);
        let live = h.has_live_state(version);
        for t in (0..h.list_len(p, PlayerList::Towns)).rev() {
            let Some(town) = h.unpatrolled_town(p, t) else { continue };
            if !(live && h.adopt_town_patrol(p, town)) {
                h.town_refresh(town);
            }
        }
        if first == 0 && second < 0xd7 {
            each_unit(h, p, |h, u| {
                h.restore_off_map(p, u);
            });
        } else {
            h.repair_off_map(p);
        }
        h.recount_heroes(p);
        result
    }
}

// ---- the second batch (the groups lane, round 2): the sight pulse, the map restrictions, the camouflage power, the
// construction site and team searches, the citizens' passability, the class button swap, the terrain's visibility,
// the patrol search, the damage, the tech tree's reset, the complex-unit walk and the constructors

/// `kTechDock`, `kTechNavyYard`, `kTechLighthouseOfAlexandria`, `kTechHurricane` (off on a waterless map)
const WATER_TECHS: [i64; 4] = [2023, 10007, 3047, 1022];
/// `kTechSpaceDock`, `kTechSpaceTurret`, `kTechMeteorStorm`, `kTechOrbitalSpaceStation` (off off a space map)
const SPACE_TECHS: [i64; 4] = [15000, 15009, 1089, 15029];
/// `kUnitTypeDock`, `kUnitTypeSpaceDock` (the Ctrl+D selection's unit type)
const TYPE_DOCK: i32 = 0x24;
const TYPE_SPACE_DOCK: i32 = 0x2d8;
/// `kUnitTypeCitizen`
const TYPE_CITIZEN: i64 = 0x20;
/// `kActionIdle`
#[cfg(not(test))]
const ACTION_IDLE: i64 = 5000;
/// `kWorldCamouflageTiming`
pub(super) const WORLD_CAMOUFLAGE_TIMING: u32 = 85;

/// `PulseSight(by id, sight, id)`: the unit of the id (or every placed unit of type `id`) shows `sight` around it
/// for a moment (its sight raised by the difference to its line of sight, on, then back to 0, on).
pub fn pulse_sight<H: PlayerBodyHost>(h: &mut H, p: u64, by_id: bool, sight: f32, id: i32) {
    let mut units = Vec::new();
    if by_id {
        let unit = h.inspect(|_, records| records.member_by_id(id as u32));
        if unit != 0 {
            units.push(unit);
        }
    } else {
        each_unit(h, p, |h, u| {
            let v = h.unit(u);
            if v.has_tile_node && v.unit_type == id as i64 {
                units.push(u);
            }
        });
    }
    for u in units {
        let los = h.line_of_sight(u);
        let s = sight - los;
        h.complex_sight_off(u);
        h.set_sight(u, s);
        h.sight_on(u);
        h.complex_sight_off(u);
        h.sight_zero(u);
        h.sight_on(u);
    }
}

/// `ApplyMapRestrictions()`: the local player loses the Ctrl+D hot key; a waterless map forbids the water
/// technologies (else the local player's Ctrl+D selects its docks), a map off space the space ones (else its space
/// docks).
/// Consume in order. Yield the local shortcut removal before any tech changes,
/// then each permitted binding before checking the next map restriction.
pub fn apply_map_restrictions<H: PlayerBodyHost>(h: &mut H, p: u64) -> impl Iterator<Item = Option<i32>> + '_ {
    let local = h.is_local(p);
    let restrictions = [
        (H::waterless as fn(&mut H, u64) -> bool, WATER_TECHS, TYPE_DOCK),
        (H::excludes_space_docks, SPACE_TECHS, TYPE_SPACE_DOCK),
    ];
    local.then_some(None).into_iter().chain(restrictions.into_iter().filter_map(move |(forbid, techs, dock)| {
        if forbid(h, p) {
            for t in techs {
                h.allow_tech(p, t, false);
            }
            None
        } else {
            h.is_local(p).then_some(Some(dock))
        }
    }))
}

/// `EnableCamouflagePower()` (`on`) / `DisableCamouflagePower()`: with the power, each complex unit of its set gets
/// the cloak timer when idle (on), or is uncloaked and made uncloakable with its timers cleared (off).
pub fn camouflage<H: PlayerBodyHost>(h: &mut H, p: u64, on: bool) {
    if h.has_camouflage(p) {
        h.apply_camouflage(p, on);
    }
}

fn distance_squared(a: (i32, i32), b: (i32, i32)) -> i32 {
    let (dx, dy) = (a.0.wrapping_sub(b.0), a.1.wrapping_sub(b.1));
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

/// `GetNearestConstructionSite(unit)`: the first nearest site within a squared distance below 100 (0 none).
pub fn nearest_construction_site<H: PlayerBodyHost>(h: &mut H, p: u64, unit: u64) -> u64 {
    let mut result = 0;
    let mut best: i32 = 100;
    let center = h.unit_tile(unit);
    for i in 0..h.list_len(p, PlayerList::Sites) {
        let site = h.list_at(p, PlayerList::Sites, i);
        let d = distance_squared(center, h.unit_tile(site));
        if d < best {
            result = site;
            best = d;
        }
    }
    result
}

/// `GetCitizenPassability()`: the citizens' terrain mask as passability flags (1 land 4, 0x200 1, 2 2, 0x1000 8).
pub fn citizen_passability<H: PlayerBodyHost>(h: &mut H, p: u64) -> i32 {
    let stats = h.class_stats(p, TYPE_CITIZEN);
    let mut result = 0;
    if stats != 0 {
        let flags = h.terrain_mask(stats);
        if flags & 1 != 0 {
            result = 4;
        }
        if flags & 0x200 != 0 {
            result |= 1;
        }
        if flags & 2 != 0 {
            result |= 2;
        }
        if flags & 0x1000 != 0 {
            result |= 8;
        }
    }
    result
}

/// `GetTeamIndex()`: the first team holding the player's id (0 none).
pub fn team_index<H: PlayerBodyHost>(h: &mut H, p: u64) -> usize {
    let id = h.player_id(p);
    h.team_of(p, id)
}

/// `SwapClassButtonMedia(class, first, second)`: a human player whose class's buttons are loaded releases the
/// first button and acquires the second.
pub fn swap_class_button_media<H: PlayerBodyHost>(h: &mut H, p: u64, class: i64, first: u64, second: u64) {
    let stats = h.class_stats(p, class);
    if stats == 0 || h.button_loads(stats) <= 0 || !h.is_human(p) {
        return;
    }
    if first != 0 {
        h.button_release(first);
    }
    if second != 0 {
        h.button_acquire(second);
    }
}

pub(super) fn copy_visibility(map: &mut crate::world::Map, index: usize) {
    let size = map.size() as u32;
    for x in 0..size {
        for y in 0..size {
            if let Some(tile) = map.tile(i64::from(x), i64::from(y)) {
                let count = tile.visibility(index) as u16;
                map.terrain.set_tile_reference_count(x, y, count);
            }
        }
    }
}

#[test]
fn visibility_copies_the_selected_players_byte_and_skips_grid_holes() {
    let mut map = crate::world::Map::new(1.0);
    map.rts.mSize = 4;
    map.rts.mU19561C = 4;
    map.reserve_tiles(16);
    map.reset_grid(16);
    let (index, _) = map.take_next_tile(2.5).unwrap();
    map.set_grid_slot(1, 2, Some(index));
    map.tile_mut(1, 2).unwrap().set_visibility_word(1, 0x1234_abcd);
    map.terrain.create_flat_mesh(4, 4);
    map.terrain.set_tile_reference_count(2, 1, 91);
    copy_visibility(&mut map, 3);
    assert_eq!(map.terrain.tile(1, 2).reference_count, 0x34);
    assert_eq!(map.terrain.tile(2, 1).reference_count, 91);
    copy_visibility(&mut map, 2);
    assert_eq!(map.terrain.tile(1, 2).reference_count, 0xcd);
}

/// Copy visibility to the published terrain in column order under a single map borrow.
pub fn refresh_terrain_visibility<H: PlayerBodyHost>(h: &mut H, p: u64) {
    h.refresh_visibility(p);
}

/// GetPatrolGroup: the first list entry with the saved ID, including
/// the original zero fallback for an empty or stale list slot.
pub(super) struct PatrolById(pub u32);

impl crate::units::player::PlayerQuery for PatrolById {
    type Output = u64;
    fn read(self, world: &crate::World, player: u64) -> u64 {
        let lists =
            world.player_by_handle(player).and_then(|owner| owner.lists.as_deref()).expect("live player for mLists");
        lists[PlayerList::Patrols]
            .iter()
            .copied()
            .find(|&g| world.patrol_groups().get_raw(g).map_or(0, |route| route.id()) == self.0)
            .unwrap_or(0)
    }
}

/// `DamageTaken(from, amount, unit)`: the damage counted against its player; an enemy's puts the player in combat.
pub fn damage_taken<H: PlayerBodyHost>(h: &mut H, p: u64, from: i64, amount: i64) {
    h.record_damage(p, (from as usize, amount as i32));
    if from == 0 {
        return;
    }
    if h.is_enemy_attacker(p, from as usize) {
        h.set_combat(p, 2);
    }
}

/// `ResetTechTree()`: the game's tree copied in and bound to the player, the population bonus and tribute fee reset.
pub fn reset_tech_tree<H: PlayerBodyHost>(h: &mut H, p: u64) {
    h.tech_copy(p);
    h.bind_tree_and_reset_economy(p);
}

/// `GetNextComplexUnit(unit)`: the next unit after `unit` (the first for 0) with a complex unit, its complex unit (0
/// at the end, or for a player whose last unit is none).
pub fn next_complex_unit<H: PlayerBodyHost>(h: &mut H, p: u64, unit: u64) -> u64 {
    let mut result = 0;
    let mut u = unit;
    if h.last_unit(p) != 0 {
        if u == 0 {
            u = h.next_player_unit(p, 0);
            result = h.complex_of(u);
        }
        while u != 0 && result == 0 {
            u = h.next_player_unit(p, u);
            if u != 0 {
                result = h.complex_of(u);
            }
        }
    }
    result
}

/// The two controller types supported by player construction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewKind {
    Human,
    Computer,
}

fn prepare_controller(pl: &mut crate::world::Player, kind: NewKind) {
    use super::player_objects::{ComputerPlayerHandle, HumanPlayerHandle};
    pl.objects.mComputerPlayer = ComputerPlayerHandle::NONE;
    pl.objects.mHumanPlayer = HumanPlayerHandle::NONE;
    if kind == NewKind::Human {
        pl.kind.mKind = super::player_kind::EeUnitsPlayerKindTag::Human;
        pl.names.mHumanName.assign_str("");
        pl.objects.mHumanPlayer = HumanPlayerHandle::from_raw(pl.as_handle() as usize);
    }
}

/// The viewed-unit fields, list containers and group queues belong to the
/// allocation before it becomes visible, including during reset callbacks.
struct RegisterPlayer(Box<crate::world::Player>);

impl RegisterPlayer {
    fn install(self, w: &mut crate::World) -> u64 {
        let mut player = self.0;
        player.objects.mViewedUnit = super::player_objects::RtsUnitHandle::NONE;
        player.objects.mSelectedViewedUnit = super::player_objects::RtsUnitHandle::NONE;
        reset_queues(&mut player);
        player.lists = Some(Box::default());
        player.group_lists = Some(go::EeUnitsPlayerGroups::default());
        w.register_unplaced_player(player)
    }
}

/// Initial game options. Loaded players retain the values read from their save instead.
pub struct StartingResources {
    pub citizens: i32,
    pub civ_points: Option<u32>,
    pub caps: [i32; 5],
}

struct StagePlayer {
    index: usize,
    handle: u64,
    initial: Option<StartingResources>,
}

impl StagePlayer {
    fn stage(self, world: &mut crate::World) {
        // A previous game may still occupy this slot. Always initialize the
        // exact new allocation, independently of which player is visible.
        if let Some(initial) = self.initial {
            let player = world.player_by_handle_mut(self.handle).expect("new player registered before staging");
            if let Some(points) = initial.civ_points {
                player.civilization.mMaxPoints = points;
                player.civilization.mAvailablePoints = points;
            }
            player.fields.mMaxStartingCitizens = initial.citizens;
            player.saved.mResourceCaps[2..].copy_from_slice(&initial.caps);
        }
        if let Some(id) = crate::ids::PlayerId::from_index(self.index) {
            world.stage_player(id, self.handle as usize);
        }
    }
}

/// Normal game and replacement players rebind their tree. Editor-created
/// players instead retain the binding from their named constructor.
#[derive(Clone, Copy)]
pub enum TreeBinding {
    Keep,
    Bind,
}

struct InstallPlayer {
    slot: Option<crate::ids::PlayerId>,
    handle: u64,
    binding: TreeBinding,
}

impl InstallPlayer {
    fn install(self, world: &mut crate::World) -> (Option<Box<crate::world::Player>>, Option<crate::ids::TechTreeId>) {
        // None rebinds an unchanged RTS slot without replacing its owner.
        let old = self.slot.and_then(|slot| {
            if self.handle == 0 {
                world.take_player(slot)
            } else {
                world.install_player_from_handle(slot, self.handle)
            }
        });
        if matches!(self.binding, TreeBinding::Keep) {
            return (old, None);
        }
        let slot = world.player_id_of_addr(self.handle as usize).expect("installed technology owner");
        let player = world.player(slot).expect("technology owner occupies a slot");
        let tree = TreeOwner::of(player).bind(world);
        (old, Some(tree))
    }
}

struct TreeOwner {
    tree: crate::ids::TechTreeId,
    player: super::player_objects::HumanPlayerHandle,
    index: i32,
}

impl TreeOwner {
    fn of(player: &crate::world::Player) -> Self {
        Self {
            tree: player.objects.mTechnologies.expect("player has a technology tree"),
            player: super::player_objects::HumanPlayerHandle::from_raw(player.as_handle() as usize),
            index: player.raw_id() as i32,
        }
    }

    fn bind(self, world: &mut crate::World) -> crate::ids::TechTreeId {
        let record = world.tech_mut().tree_fields_mut(self.tree);
        record.mPlayer = self.player;
        record.mPlayerIndex = self.index;
        self.tree
    }
}

enum ResetTarget {
    Controller(NewKind),
    Economy,
}

/// Runs after Reset or the global tree copy returns. Neither external call
/// can retain a borrow of the player or of the old tree.
struct FinishReset {
    handle: u64,
    target: ResetTarget,
    bind_tree: bool,
}

impl FinishReset {
    fn finish(self, world: &mut crate::World) {
        let Some(player) = world.player_by_handle_mut(self.handle) else {
            assert!(matches!(self.target, ResetTarget::Economy), "registered player");
            return;
        };
        // SetPlayer immediately overwrote SetPlayerIndex with the actual
        // player ID. No callback observed the intermediate assignment.
        let owner = self.bind_tree.then(|| TreeOwner::of(player));
        match self.target {
            ResetTarget::Controller(kind) => prepare_controller(player, kind),
            ResetTarget::Economy => {
                player.fields.mBB44 = false;
                player.fields.mPopulationLimitBonus = 0;
                player.fields.mTributeFee = super::player::EE_UNITS_PLAYER_TRIBUTE_FEE;
            }
        }
        if let Some(owner) = owner {
            owner.bind(world);
        }
    }
}

struct RetirePlayer(u64);

impl RetirePlayer {
    fn detach(self, w: &mut crate::World) -> Option<Box<crate::world::Player>> {
        let mut player = super::us_fill::detach_player(w, self.0 as usize)?;
        reset_queues(&mut player);
        Some(player)
    }
}

fn reset_queues(p: &mut crate::world::Player) {
    p.fields.mQueued.map.clear();
    p.fields.mWonderState.counts.clear();
    p.fields.mWonderState.powers.clear();
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::tech::tree_objects as to;
    use crate::units::player_native::PlayerMutation;
    use crate::units::{
        group_host::{GameGroups, GroupWorld, OwnedGroups},
        group_obj::GroupHost,
    };
    use crate::units::{
        player::{self, with_player_in, with_player_mut_in, PlayerQuery},
        player_events, player_lists, player_native as native, player_objects as po, player_rest, player_units,
        player_upgrades, rec, unit_calls as vc, upgrade_media,
    };

    impl PlayerMutation for RegisterPlayer {
        type Output = u64;
        fn apply_in(self, w: &mut crate::World) -> u64 {
            self.install(w)
        }
    }
    impl PlayerMutation for StagePlayer {
        type Output = ();
        fn apply_in(self, world: &mut crate::World) {
            self.stage(world);
        }
    }

    pub fn stage_player(index: usize, handle: u64, initial: Option<StartingResources>) {
        StagePlayer { index, handle, initial }.apply();
    }

    impl PlayerMutation for InstallPlayer {
        type Output = (Option<Box<crate::world::Player>>, Option<crate::ids::TechTreeId>);
        fn apply_in(self, world: &mut crate::World) -> Self::Output {
            self.install(world)
        }
    }

    pub fn install_player(
        slot: Option<crate::ids::PlayerId>,
        handle: u64,
        binding: TreeBinding,
    ) -> Option<crate::ids::TechTreeId> {
        // Drop the previous allocation after releasing the World borrow.
        let (_old, tree) = InstallPlayer { slot, handle, binding }.apply();
        tree
    }

    impl PlayerMutation for FinishReset {
        type Output = ();
        fn apply_in(self, world: &mut crate::World) {
            self.finish(world);
        }
    }

    impl PlayerMutation for RetirePlayer {
        type Output = Option<Box<crate::world::Player>>;
        fn apply_in(self, w: &mut crate::World) -> Self::Output {
            self.detach(w)
        }
    }

    /// Register before group creation. The original named constructor
    /// binds the technology tree to the player only after Reset.
    pub fn construct(
        player: Box<crate::world::Player>,
        kind: NewKind,
        named: bool,
        game: impl crate::tech::nodes::TechGame + 'static,
    ) -> u64 {
        let p = RegisterPlayer(player).apply();
        let h = &mut GameGroups;
        reset(h, p, std::sync::Arc::new(game));
        FinishReset { handle: p, target: ResetTarget::Controller(kind), bind_tree: named }.apply();
        if kind == NewKind::Computer {
            crate::cp::player_game::ee_cp_pl_construct(p);
        }
        p
    }

    /// Release gameplay objects while the player is still registered.
    /// The detached allocation owns its remaining lists, so dropping them
    /// and shutting down game-side alerts cannot reenter a borrowed World.
    pub fn destroy(p: u64) -> Option<Box<crate::world::Player>> {
        release_resources(&mut GameGroups, p);
        let mut pl = RetirePlayer(p).apply()?;
        pl.lists = None;
        pl.group_lists = None;
        Some(pl)
    }

    // Return only stable IDs to tree operations, which may call back into the player.
    fn tech_tree_in(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) -> Option<crate::ids::TechTreeId> {
        owner.inspect(|w| with_player_in(w, player, |p| p.objects.mTechnologies).flatten())
    }

    pub(crate) struct CreateTechTree(pub u64, pub std::sync::Arc<dyn crate::tech::nodes::TechGame>);
    impl PlayerMutation for CreateTechTree {
        type Output = crate::ids::TechTreeId;
        fn apply_in(self, world: &mut crate::World) -> Self::Output {
            let id = world.tech_mut().create_player_tree(Some(self.1));
            world.player_by_handle_mut(self.0).expect("creating player tree").objects.mTechnologies = Some(id);
            id
        }
    }
    #[derive(Default)]
    struct Restrictions {
        waterless: bool,
        not_space: bool,
    }
    struct MapTraits;
    impl PlayerQuery for MapTraits {
        type Output = Restrictions;
        fn read(self, w: &crate::World, _: u64) -> Self::Output {
            let Some(map) = crate::world::WorldView::from_world(w).and_then(|v| v.map()) else {
                return Restrictions::default();
            };
            Restrictions {
                waterless: map.fields().get().mMapCharacteristics & 2 == 2,
                not_space: !map.as_map().terrain.is_space_map(),
            }
        }
    }
    struct TeamIndex(u32);
    impl PlayerQuery for TeamIndex {
        type Output = usize;
        fn read(self, w: &crate::World, _: u64) -> usize {
            use crate::app::teams_ffi::{contains_in, count_in};
            (0..count_in(w)).find(|&index| contains_in(w, index, self.0)).unwrap_or(0)
        }
    }
    struct Attacker(usize);
    impl PlayerQuery for Attacker {
        type Output = bool;
        fn read(self, w: &crate::World, player: u64) -> bool {
            let Some(world) = crate::world::WorldView::from_world(w) else { return false };
            let attacker = world.player_in(w, self.0);
            if attacker.as_ref().is_some_and(|other| other.handle() == player) {
                return false;
            }
            let index = attacker.map_or(0, |other| other.id()) as usize;
            w.player_by_handle(player).is_some_and(|p| p.saved.mEnemies[index] as i64 != 0)
        }
    }
    struct CamouflageUnits;
    impl PlayerQuery for CamouflageUnits {
        type Output = u64;
        fn read(self, w: &crate::World, _: u64) -> u64 {
            // The power table also has entries for unloaded slots.
            let id = crate::tech_consts::EECivPowerID::kCivPowerCamouflage as i32;
            let index = (id - crate::tech::civ::POWER_FIRST) as usize;
            w.tech()
                .civ
                .powers
                .get(index)
                .map_or(0, |power| crate::app::unit_sets::set_handle_in(w, power.mUnitSet as u32 as usize))
        }
    }
    struct CamouflageMember {
        unit: u64,
        set: u64,
        on: bool,
    }
    impl PlayerQuery for CamouflageMember {
        type Output = Option<u64>;
        fn read(self, w: &crate::World, _: u64) -> Self::Output {
            let unit = crate::world::UnitView::from_world_handle(w, self.unit)?;
            let complex = unit.complex_unit_handle_in(w);
            if complex == 0 {
                return None;
            }
            let kind = unit.class_in(w).map_or(0, |c| c.unit_type() as u32);
            if !crate::app::unit_sets::contains_handle_in(w, self.set, kind) {
                return None;
            }
            if self.on && crate::world::UnitView::from_world_handle(w, complex)?.command_type() as i64 != ACTION_IDLE {
                return None;
            }
            Some(complex)
        }
    }
    struct CreateUpgrade {
        player: u64,
        index: usize,
    }
    impl PlayerMutation for CreateUpgrade {
        type Output = ();
        fn apply_in(self, world: &mut crate::World) {
            let upgrade = u16::try_from(self.index)
                .map_or(0, |index| crate::units::uc_rest::create_upgrade(world, crate::ids::ClassId::new(index)));
            world.player_by_handle_mut(self.player).expect("live player").objects.upgrades[self.index] = upgrade;
        }
    }

    struct Camouflage {
        player: u64,
        on: bool,
    }

    impl PlayerMutation for Camouflage {
        type Output = ();
        fn apply_in(self, world: &mut crate::World) {
            let set = CamouflageUnits.read(world, self.player);
            if set == 0 {
                return;
            }
            // Only flags and timers change. Neither the owner list nor the
            // part links can be changed by a callback during this walk.
            let mut unit = 0;
            while let Some(next) = player_units::next_unit_in(world, self.player, unit) {
                if next == 0 {
                    break;
                }
                unit = next;
                let member = CamouflageMember { unit, set, on: self.on };
                if let Some(target) = member.read(world, self.player) {
                    let timer = self
                        .on
                        .then(|| ee_data::tables::ee_data_world_entry(WORLD_CAMOUFLAGE_TIMING).mLongValue as u32);
                    player_rest::camouflage_timer(world.units_mut(), target, timer);
                }
            }
        }
    }

    struct OldSaveOffMap(u64);
    impl PlayerQuery for OldSaveOffMap {
        type Output = Option<player_lists::OffMapOp>;
        fn read(self, w: &crate::World, _: u64) -> Self::Output {
            let u = rec::unit_in(w, self.0)?;
            let x = u.rts.mTileX;
            if x != OFF_MAP {
                return None;
            }
            let time = crate::world::WorldView::from_world(w)?.game_time() as u32;
            Some(player_lists::OffMapOp::Add { unit: self.0, x, y: u.rts.mTileY, time })
        }
    }
    /// The fast client path already has its network group active.
    pub fn mark_local_selection(local: bool) {
        native::PlayerEdit::LocalSelection(local).apply();
    }

    struct BeginSelection(u64);
    impl PlayerMutation for BeginSelection {
        type Output = (u64, u64);
        fn apply_in(self, world: &mut crate::World) -> Self::Output {
            begin_selection(world, self.0)
        }
    }
    struct EndSelection {
        player: u64,
        group: u64,
    }
    impl PlayerMutation for EndSelection {
        type Output = u64;
        fn apply_in(self, world: &mut crate::World) -> Self::Output {
            end_selection(world, self.player, self.group)
        }
    }

    struct ResetTrade(u64);

    impl PlayerMutation for ResetTrade {
        type Output = std::sync::Arc<crate::world::game_hooks::SharedWorld>;
        fn apply_in(self, world: &mut crate::World) -> Self::Output {
            if let Some(p) = world.player_by_handle_mut(self.0) {
                crate::units::player_tick::reset_trade_and_buildings(&mut p.saved);
            }
            world.shared.clone()
        }
    }

    macro_rules! impl_player_body_host {
        ($($ty:tt)+) => {
            impl PlayerBodyHost for $($ty)+ {
                type MediaOwner = std::sync::Arc<crate::world::game_hooks::SharedWorld>;
                fn delete_town(&mut self, town: u64) {
                    crate::cp::town_game::delete_town_in(self.world_owner(), town);
                }
                fn delete_herd(&mut self, herd: u64) {
                    crate::cp::herd_game::delete_herd_in(self.world_owner(), herd);
                }
                fn retain_view(&mut self, unit: u64) {
                    self.reference_unit(unit);
                }
                fn release_held_unit(&mut self, unit: u64) {
                    self.dereference_unit(unit);
                }
                fn set_viewed(&mut self, player: u64, unit: u64) {
                    self.set_viewed_unit(player, unit);
                }
                fn reset_groups(&mut self, player: u64) {
                    self.world_owner().update(|w| {
                        go::ResetGroups(player).apply_in(w);
                    });
                }
                fn begin_selection_message(&mut self, player: u64) -> (u64, u64) {
                    self.world_owner().update(|w| BeginSelection(player).apply_in(w))
                }
                fn end_selection_message(&mut self, player: u64, group: u64) -> u64 {
                    self.world_owner().update(|w| EndSelection { player, group }.apply_in(w))
                }
                fn selected_viewed(&mut self, player: u64) -> u64 {
                    self.world_owner()
                        .inspect(|w| with_player_in(w, player, |p| p.objects.mSelectedViewedUnit.raw() as u64))
                        .unwrap_or_default()
                }
                fn set_selected_viewed(&mut self, player: u64, unit: u64) {
                    self.world_owner().update(|w| {
                        with_player_mut_in(w, player, |p| {
                            p.objects.mSelectedViewedUnit = po::RtsUnitHandle::from_raw(unit as usize);
                        });
                    });
                }
                fn next_complex(&mut self, player: u64, previous: u64) -> u64 {
                    next_complex_unit(self, player, previous)
                }
                fn unbuilt_wall(&mut self, unit: u64) -> bool {
                    self.world_owner()
                        .inspect(|w| {
                            let u = rec::unit_in(w, unit)?;
                            let c = w.class(u.unit.mUnitClass?)?;
                            Some(c.fields.mIsWall && !u.complex.mIsBuilt)
                        })
                        .unwrap_or(false)
                }
                fn unregister_doppelgangers(&mut self, player: u64) {
                    use crate::units::dm_body;
                    dm_body::unregister_player(&mut dm_body::game::Game::for_owner(self.world_owner()), player);
                }
                fn clear_events(&mut self, player: u64, owned: bool) {
                    player_events::clear(player, owned);
                }
                fn unit_class_count(&mut self) -> usize {
                    self.world_owner().inspect(|w| player_upgrades::SlotAt(0).query_in(w, 0).count)
                }
                fn create_upgrade(&mut self, player: u64, index: usize) {
                    self.world_owner().update(|w| CreateUpgrade { player, index }.apply_in(w));
                }
                fn destroy_upgrade(&mut self, player: u64, index: usize) {
                    upgrade_media::game::destroy_player_upgrade(player, index);
                }
                fn upgrades_clear(&mut self, player: u64) {
                    player_upgrades::clear(player);
                }
                type TreeGame = std::sync::Arc<dyn crate::tech::nodes::TechGame>;
                fn create_tech_tree(&mut self, player: u64, game: Self::TreeGame) {
                    self.world_owner().update(|w| {
                        CreateTechTree(player, game).apply_in(w);
                    });
                }
                fn tech_copy(&mut self, player: u64) {
                    if let Some(id) = tech_tree_in(self.world_owner(), player) {
                        to::copy_database_in(self.world_owner(), id);
                    }
                }
                fn tech_delete(&mut self, player: u64) {
                    if let Some(id) = tech_tree_in(self.world_owner(), player) {
                        to::delete_tree_in(self.world_owner(), id);
                    }
                }
                fn tech_null(&mut self, player: u64) {
                    self.world_owner().update(|w| {
                        with_player_mut_in(w, player, |pl| {
                            pl.objects.mTechnologies = None;
                        });
                    });
                }
                fn reset_controls(&mut self, player: u64) {
                    self.world_owner().update(|w| {
                        native::PlayerEdit::ResetControls { player }.apply_in(w);
                    });
                }
                fn atc_delete(&mut self, player: u64, index: usize) {
                    crate::units::atc::delete(player, index);
                }
                fn atc_repair(&mut self, player: u64, index: usize) -> i32 {
                    self.world_owner()
                        .inspect(|w| with_player_in(w, player, |p| p.objects.mAirTraffic[index]))
                        .flatten()
                        .map_or(0, crate::units::atc::host_repair_pointers)
                }
                fn world_long(&mut self, row: u32) -> i32 {
                    ee_data::tables::ee_data_world_entry(row).mLongValue
                }
                fn graphic_effect(&mut self, assets: &Self::MediaOwner, id: i64) -> u64 {
                    assets.graphic_effects.get(id as u32) as u64
                }
                fn media_load(&mut self, assets: &Self::MediaOwner, media: u64) {
                    assets.object_media(media as usize, true);
                }
                fn media_unload(&mut self, assets: &Self::MediaOwner, media: u64) {
                    assets.object_media(media as usize, false);
                }
                fn rts_repair(&mut self, player: u64, version: (u32, u32)) {
                    player_units::repair_pointers(player, version);
                }
                fn make_saved_towns(&mut self, player: u64) -> bool {
                    crate::units::town_save::repair(self.world_owner(), player, false)
                }
                fn apply_saved_towns(&mut self, player: u64) {
                    crate::units::town_save::repair(self.world_owner(), player, true);
                }
                fn next_player_unit(&mut self, player: u64, previous: u64) -> u64 {
                    player_units::next(player, previous)
                }
                fn has_live_state(&mut self, version: (u32, u32)) -> bool {
                    crate::save_versions::EESaveHasLiveState(version.0, version.1)
                }
                fn add_to_town(&mut self, player: u64, unit: u64) {
                    if let Some(refs) = player::refs_of(player) {
                        player::with_ref(&refs, |p| p.add_unit_to_town(unit));
                    }
                }
                fn has_civ_points(&mut self, player: u64) -> bool {
                    self.world_owner()
                        .inspect(|w| {
                            with_player_in(w, player, |pl| {
                                !pl.civilization.mNoPointsAdded && pl.civilization.mAvailablePoints != 0
                            })
                        })
                        .unwrap_or(false)
                }
                fn recount_population(&mut self, player: u64) {
                    player_units::recount_roster(&[player]);
                }
                fn recount_heroes(&mut self, player: u64) {
                    if let Some(refs) = player::refs_of(player) {
                        player::with_ref(&refs, |p| p.recount_heroes_and_teleporters());
                    }
                }
                fn herd_repair(&mut self, herd: u64, version: (u32, u32)) {
                    crate::cp::herd_game::repair_pointers_in(self.world_owner(), herd, version);
                }
                fn register_herds(&mut self, player: u64) {
                    player_rest::register(&mut player_rest::game::Game, player, 1);
                }
                fn events_repair(&mut self, player: u64, version: (u32, u32)) -> i32 {
                    let _ = version;
                    player_events::repair(player);
                    0
                }
                fn requeue(&mut self, player: u64) {
                    if let Some(refs) = player::refs_of(player) {
                        player::requeue(&refs);
                    }
                }
                fn capitols(&mut self, player: u64) -> i32 {
                    self.world_owner()
                        .inspect(|w| with_player_in(w, player, |pl| pl.saved.mNumCapitols))
                        .unwrap_or_default()
                }
                fn tech_obsolete(&mut self, player: u64, tech: i64) -> bool {
                    self.world_owner().inspect(|world| {
                        with_player_in(world, player, |p| p.objects.mTechnologies).flatten().is_some_and(|tree| {
                            let node = world.tech().tree_get(tree, tech as i32).expect("the tree's tech node");
                            world.tech().is_obsolete(node)
                        })
                    })
                }
                fn allow_tech(&mut self, player: u64, tech: i64, allowed: bool) {
                    self.world_owner().update(|world| {
                        if let Some(tree) = with_player_in(world, player, |p| p.objects.mTechnologies).flatten() {
                            let node = world.tech().tree_get(tree, tech as i32).expect("the tree's tech node");
                            world.tech_mut().fields_mut(node).mIsAllowed = allowed;
                        }
                    });
                }
                fn town_refresh(&mut self, town: u64) {
                    native::refresh_town_in(self.world_owner(), town);
                }
                fn media_batch(&mut self, player: u64) -> (Self::MediaOwner, usize) {
                    self.inspect(|world, _| {
                        let lists = world
                            .player_by_handle(player)
                            .and_then(|p| p.lists.as_deref())
                            .expect("live player for mLists");
                        (world.shared.clone(), lists[PlayerList::Media].len())
                    })
                }
                fn repatrol_unit(&mut self, player: u64, index: usize) -> Option<u64> {
                    self.inspect(|world, _| repatrol_unit(world, player, index))
                }
                fn nearest_town(&mut self, unit: u64) -> u64 {
                    crate::units::cu_world::find_nearest_town(&mut crate::units::cu_body::game::Game::default(), unit)
                }
                fn repatrol_point(&mut self, town: u64, unit: u64) -> Option<(u64, u64)> {
                    self.inspect(|world, _| repatrol_point(world, town, unit))
                }
                fn new_patrol_goal(&mut self, point: u64, patrol: u64) -> u64 {
                    crate::units::goal_calls::patrol(true, patrol, point)
                }
                fn keep_mobile(&mut self, group: u64) {
                    crate::units::ag_host::ee_units_ag_keep_mobile(group);
                }
                fn plan_patrol(&mut self, group: u64) {
                    // Restoring a patrol enqueues patrol goals, never local order markers.
                    crate::units::ag::plan(&mut crate::units::ag_host::AgGame(None), group);
                }
                fn kill_stranded(&mut self, unit: u64) {
                    vc::game::kill(unit, false, false, false);
                }
                fn kill_unit(&mut self, player: u64, unit: u64) {
                    let _ = self.world_owner().update(|w| {
                        native::PlayerEdit::Kill { player: player.into(), unit, force: false }.apply_in(w)
                    });
                }
                fn unpatrolled_town(&mut self, player: u64, index: usize) -> Option<u64> {
                    self.world_owner().inspect(|w| player_rest::UnpatrolledTown(index).query_in(w, player))
                }
                fn restore_off_map(&mut self, player: u64, unit: u64) {
                    let entry = self.world_owner().inspect(|w| OldSaveOffMap(unit).query_in(w, player));
                    if let Some(entry) = entry {
                        player_lists::player_off_map(player, entry);
                    }
                }
                fn line_of_sight(&mut self, unit: u64) -> f32 {
                    use crate::units::cu_records::{FloatField, RecordQuery};
                    FloatField::LineOfSight.live(unit)
                }
                fn complex_sight_off(&mut self, unit: u64) {
                    vc::game::sight_here(self.complex_of(unit), false);
                }
                fn set_sight(&mut self, unit: u64, value: f32) {
                    self.world_owner().update(|w| {
                        native::PlayerEdit::Sight { unit, value: Some(value) }.apply_in(w);
                    });
                }
                fn sight_zero(&mut self, unit: u64) {
                    self.world_owner().update(|w| {
                        native::PlayerEdit::Sight { unit, value: None }.apply_in(w);
                    });
                }
                fn sight_on(&mut self, unit: u64) {
                    vc::game::sight_here(unit, true);
                }
                fn is_local(&mut self, player: u64) -> bool {
                    crate::units::player::local_player(player) == Some(player)
                }
                fn waterless(&mut self, player: u64) -> bool {
                    self.world_owner().inspect(|w| MapTraits.query_in(w, player)).waterless
                }
                fn excludes_space_docks(&mut self, player: u64) -> bool {
                    self.world_owner().inspect(|w| MapTraits.query_in(w, player)).not_space
                }
                fn has_camouflage(&mut self, player: u64) -> bool {
                    crate::units::player_civ::has_power(
                        player as usize,
                        crate::tech_consts::EECivPowerID::kCivPowerCamouflage as i32,
                    )
                }
                fn apply_camouflage(&mut self, player: u64, on: bool) {
                    self.world_owner().update(|w| Camouflage { player, on }.apply_in(w));
                }
                fn unit_tile(&mut self, unit: u64) -> (i32, i32) {
                    self.world_owner()
                        .inspect(|w| rec::unit_in(w, unit).map(|u| (u.rts.mTileX, u.rts.mTileY)))
                        .unwrap_or_default()
                }
                fn class_stats(&mut self, player: u64, class: i64) -> u64 {
                    self.world_owner()
                        .inspect(|w| player_upgrades::SlotAt(class as u32 as usize).query_in(w, player).upgrade)
                }
                fn terrain_mask(&mut self, stats: u64) -> u32 {
                    self.world_owner().inspect(|w| w.upgrade(stats).map(|s| s.fields.mTerrainMask)).unwrap_or_default()
                }
                fn team_of(&mut self, player: u64, id: u32) -> usize {
                    self.world_owner().inspect(|w| TeamIndex(id).query_in(w, player))
                }
                fn button_loads(&mut self, stats: u64) -> i32 {
                    self.world_owner()
                        .inspect(|w| w.upgrade(stats).map(|s| s.fields.mButtonLoadCount))
                        .unwrap_or_default()
                }
                fn is_human(&mut self, player: u64) -> bool {
                    self.world_owner().inspect(|w| {
                        with_player_in(w, player, |p| !p.objects.mHumanPlayer.is_null()).unwrap_or(false)
                    })
                }
                fn button_release(&mut self, button: u64) {
                    crate::world::unit_class_fields::ButtonHandle::from_raw(button as usize).load_media(false);
                }
                fn button_acquire(&mut self, button: u64) {
                    crate::world::unit_class_fields::ButtonHandle::from_raw(button as usize).load_media(true);
                }
                fn refresh_visibility(&mut self, player: u64) {
                    self.world_owner().update(|w| {
                        native::PlayerEdit::TerrainVisibility { player }.apply_in(w);
                    });
                }
                fn record_damage(&mut self, player: u64, (attacker, amount): (usize, i32)) {
                    self.world_owner().update(|w| {
                        with_player_mut_in(w, player, |pl| pl.fields.mDamageFrom[attacker] += amount);
                    });
                }
                fn is_enemy_attacker(&mut self, player: u64, from: usize) -> bool {
                    self.world_owner().inspect(|w| Attacker(from).query_in(w, player))
                }
                fn set_combat(&mut self, player: u64, state: i64) {
                    self.world_owner().update(|w| {
                        with_player_mut_in(w, player, |pl| {
                            pl.saved.mCombatState = state as _;
                        });
                    });
                }
                fn bind_tree_and_reset_economy(&mut self, player: u64) {
                    self.world_owner().update(|w| {
                        FinishReset { handle: player, target: ResetTarget::Economy, bind_tree: true }.apply_in(w);
                    });
                }
                fn last_unit(&mut self, player: u64) -> u64 {
                    self.world_owner()
                        .inspect(|w| with_player_in(w, player, |pl| pl.objects.mLastUnit.raw() as u64))
                        .unwrap_or_default()
                }
                fn complex_of(&mut self, unit: u64) -> u64 {
                    self.world_owner().inspect(|w| {
                        crate::world::UnitView::from_world_handle(w, unit).map_or(0, |u| u.complex_unit_handle_in(w))
                    })
                }
                fn replace_complex(&mut self, unit: u64, swaps: &[(u64, u64)]) {
                    crate::units::cu_world::replace_units(
                        &mut crate::units::cu_body::game::Game::default(),
                        unit,
                        swaps,
                    );
                }
                fn replace_air_traffic(&mut self, player: u64, swaps: &[(u64, u64)]) {
                    for i in 0..4 {
                        let id = self
                            .world_owner()
                            .inspect(|w| with_player_in(w, player, |p| p.objects.mAirTraffic[i]))
                            .flatten();
                        if let Some(id) = id {
                            crate::units::atc::ee_units_atc_replace(id, swaps);
                        }
                    }
                }
                fn reset_record(&mut self, player: u64) {
                    self.world_owner().update(|w| {
                        native::PlayerEdit::ResetRecord { player }.apply_in(w);
                    });
                }
                fn reset_trade_and_buildings(&mut self, player: u64) -> Self::MediaOwner {
                    self.world_owner().update(|w| ResetTrade(player).apply_in(w))
                }
                fn list_op(&mut self, player: u64, list: PlayerList, op: ListOp) -> u64 {
                    crate::units::player_lists::player_op_in(self.world_owner(), player, list, op)
                }
                fn clear_off_map(&mut self, player: u64) {
                    player_lists::player_off_map_in(self.world_owner(), player, player_lists::OffMapOp::Clear);
                }
                fn repair_off_map(&mut self, player: u64) {
                    let _ = self.world_owner().update(|w| native::PlayerEdit::RepairOffMap { player }.apply_in(w));
                }
                fn patrol_repair(&mut self, group: u64) {
                    crate::units::patrol_group::game_repair(group);
                }
                fn adopt_town_patrol(&mut self, player: u64, town: u64) -> bool {
                    crate::units::player_rest::adopt_town_patrol(&mut crate::units::player_rest::game::Game, player, town)
                }
            }
        };
    }

    impl_player_body_host!(GameGroups);
    impl_player_body_host!(OwnedGroups<'_>);

    /// `UnitsSwapped(swaps)`.
    pub(crate) fn ee_units_player_units_swapped(player: u64, swaps: &[(u64, u64)]) {
        units_swapped(&mut GameGroups, player, swaps)
    }
}

#[cfg(test)]
mod selection_transaction_tests {
    use super::*;
    use crate::units::player_objects::{RtsUnitHandle, SelectedGroupHandle};
    #[test]
    fn reset_binds_the_staged_owner_and_preserves_the_controller() {
        let mut world = crate::World::new();
        let tree = world.tech_mut().new_tree();
        let mut player = Box::new(crate::world::Player::new());
        player.objects.mTechnologies = Some(tree);
        player.rts.mPlayerID = 5;
        player.fields.mPopulationLimitBonus = 22;
        let handle = RegisterPlayer(player).install(&mut world);
        FinishReset { handle, target: ResetTarget::Controller(NewKind::Human), bind_tree: true }.finish(&mut world);
        assert_eq!(world.tech().tree_fields(tree).mPlayerIndex, 5);
        assert_eq!(world.player_by_handle(handle).unwrap().fields.mPopulationLimitBonus, 22);
        world.tech_mut().tree_fields_mut(tree).mPlayerIndex = 9;
        FinishReset { handle, target: ResetTarget::Economy, bind_tree: true }.finish(&mut world);
        let player = world.player_by_handle(handle).unwrap();
        assert_eq!(player.objects.mHumanPlayer.raw(), handle as usize);
        assert_eq!(player.fields.mPopulationLimitBonus, 0);
        assert_eq!(player.fields.mTributeFee, crate::units::player::EE_UNITS_PLAYER_TRIBUTE_FEE);
        assert_eq!(world.tech().tree_fields(tree).mPlayerIndex, 5);
    }

    #[test]
    fn installation_rebinds_the_tree_with_the_player_id_even_when_the_slot_is_unchanged() {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let tree = world.tech_mut().new_tree();
        let mut player = Box::new(crate::world::Player::new());
        player.objects.mTechnologies = Some(tree);
        player.rts.mPlayerID = 7;
        let handle = RegisterPlayer(player).install(&mut world);
        let install = |slot, binding| InstallPlayer { slot, handle, binding };
        world.tech_mut().tree_fields_mut(tree).mPlayerIndex = 4;
        install(Some(slot), TreeBinding::Keep).install(&mut world);
        assert_eq!(world.tech().tree_fields(tree).mPlayerIndex, 4);
        let (old, bound) = install(None, TreeBinding::Bind).install(&mut world);
        assert!(old.is_none());
        assert_eq!(bound, Some(tree));
        let record = world.tech().tree_fields(tree);
        assert_eq!(record.mPlayer.raw(), handle as usize);
        assert_eq!(record.mPlayerIndex, 7);
        assert_eq!(world.player_handle(slot), handle);
        let clear = InstallPlayer { slot: Some(slot), handle: 0, binding: TreeBinding::Keep };
        let (removed, _) = clear.install(&mut world);
        assert_eq!(removed.unwrap().as_handle(), handle);
        assert_eq!(world.player_handle(slot), 0);
    }

    #[test]
    fn staging_a_new_player_preserves_the_previous_owner_and_saved_caps() {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let mut old = Box::new(crate::world::Player::new());
        old.civilization.mMaxPoints = 101;
        world.set_player(slot, old);
        let mut player = Box::new(crate::world::Player::new());
        player.saved.mResourceCaps = [10, 20, 0, 0, 0, 0, 0];
        let handle = RegisterPlayer(player).install(&mut world);
        let stage = |world: &mut crate::World, initial| {
            StagePlayer { index: slot.index(), handle, initial }.stage(world);
        };
        stage(&mut world, Some(StartingResources { citizens: 8, civ_points: Some(55), caps: [-1, 2, 3, 4, 5] }));
        assert_eq!(world.player(slot).unwrap().civilization.mMaxPoints, 101);
        world.take_player(slot).unwrap();
        stage(&mut world, None);
        assert_eq!(world.player_handle(slot), handle);
        let staged = world.player_by_handle(handle).unwrap();
        assert_eq!(staged.civilization.mMaxPoints, 55);
        assert_eq!(staged.civilization.mAvailablePoints, 55);
        assert_eq!(staged.fields.mMaxStartingCitizens, 8);
        assert_eq!(staged.saved.mResourceCaps, [10, 20, -1, 2, 3, 4, 5]);
    }

    #[test]
    fn owners_are_fully_registered_until_their_final_detach() {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let mut old = Box::new(crate::world::Player::new());
        old.rts.mPlayerID = 1;
        let installed = old.as_handle();
        world.set_player(slot, old);
        let mut player = Box::new(crate::world::Player::new());
        player.rts.mPlayerID = 1;
        let p = RegisterPlayer(player).install(&mut world);
        let pl = world.player_by_handle_mut(p).unwrap();
        prepare_controller(pl, NewKind::Human);
        assert_eq!(pl.objects.mHumanPlayer.raw(), p as usize);
        prepare_controller(pl, NewKind::Computer);
        assert_eq!(pl.objects.mHumanPlayer.raw(), 0);
        pl.group_lists.as_mut().unwrap().running.push(9);
        pl.lists.as_deref_mut().unwrap()[PlayerList::Pending].push(7);
        let retired = RetirePlayer(p).detach(&mut world).unwrap();
        assert_eq!(retired.as_handle(), p);
        assert!(world.player_by_handle(p).is_none());
        assert_eq!(world.player_handle(slot), installed);
        assert_eq!(retired.group_lists.as_ref().unwrap().running, [9]);
        assert_eq!(retired.lists.as_ref().unwrap()[PlayerList::Pending], [7]);
    }

    #[test]
    fn a_network_selection_holds_the_original_view_and_keeps_the_updated_network_group() {
        let mut world = crate::World::new();
        let (id, unit) = world.units_mut().insert(Box::new(crate::world::unit::Unit::new(false)), false);
        let mut player = Box::new(crate::world::Player::new());
        player.objects.mActiveGroup = SelectedGroupHandle::from_raw(7);
        player.objects.mSelectedGroup = SelectedGroupHandle::from_raw(11);
        player.objects.mViewedUnit = RtsUnitHandle::from_raw(unit as usize);
        let p = world.register_unplaced_player(player);
        let before = world.units().holders(id).unwrap();
        let (saved, group) = begin_selection(&mut world, p);
        assert_eq!((saved, group), (unit, 7));
        assert_eq!(world.units().holders(id), Some(before + 1));
        assert!(world.executing_local_selection);
        let live = &mut world.player_by_handle_mut(p).unwrap().objects;
        assert_eq!(live.mActiveGroup.raw(), 11);
        live.mActiveGroup = SelectedGroupHandle::from_raw(12);
        live.mViewedUnit = RtsUnitHandle::from_raw(0);
        assert_eq!(end_selection(&mut world, p, group), 0);
        assert!(!world.executing_local_selection);
        let live = &world.player_by_handle(p).unwrap().objects;
        assert_eq!(live.mSelectedGroup.raw(), 12);
        assert_eq!(live.mActiveGroup.raw(), 7);
        assert_eq!(world.units().holders(id), Some(before + 1));
    }

    #[test]
    fn two_worlds_sharing_player_town_and_herd_handles_stay_isolated() {
        use crate::astar::objects::{with_town_fields_mut_in, AreaEdit};
        use crate::cp::{herd::EeHerdFields, town::EeTownFields};
        use crate::units::town_save::TownHost;
        use crate::units::town_split::{TownSplit, TownSplitHost};
        use crate::world::game_hooks::GameWorld;

        struct Owner(std::sync::Mutex<crate::World>);
        impl GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                match self.0.try_lock() {
                    Ok(guard) => f(&guard),
                    Err(std::sync::TryLockError::Poisoned(e)) => f(&e.into_inner()),
                    Err(std::sync::TryLockError::WouldBlock) => panic!("no nested player_body borrow"),
                }
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                match self.0.try_lock() {
                    Ok(mut guard) => f(&mut guard),
                    Err(std::sync::TryLockError::Poisoned(e)) => f(&mut e.into_inner()),
                    Err(std::sync::TryLockError::WouldBlock) => panic!("no nested player_body borrow"),
                }
            }
        }

        const TOWN_A: u64 = 0x7200;
        const TOWN_B: u64 = 0x7201;
        const HERD: u64 = 0x8200;

        struct OwnerSplit<'a> {
            owner: &'a dyn GameWorld,
            player: u64,
        }
        impl TownSplitHost for OwnerSplit<'_> {
            fn player(&self, _: u32) -> u64 {
                self.player
            }
            fn counter(&self) -> i32 {
                self.owner.inspect(|w| w.area_ids.town)
            }
            fn players(&self) -> u32 {
                1
            }
            fn area(&self, _: u64) -> Vec<u8> {
                Vec::new()
            }
            fn debug(&mut self, _: &str) {}
            fn snapshot(&self, _: u64, _: usize) -> crate::units::town_save::SavedTown {
                unreachable!()
            }
            fn edit_fields(&mut self, town: u64, edit: impl FnOnce(&mut EeTownFields)) {
                self.owner.update(|w| {
                    with_town_fields_mut_in(w, town, edit).expect("live town");
                });
            }
            fn create(&mut self, player: u64, id: i32) -> u64 {
                AreaEdit::<EeTownFields>::Create(player).run_in(self.owner, |h, t, _| {
                    t.mTownID = id;
                    h
                })
            }
            fn restore_area(&mut self, _: u64, bytes: &[u8]) -> bool {
                !bytes.is_empty()
            }
            fn delete(&mut self, town: u64) {
                AreaEdit::<EeTownFields>::Delete(town).run_in(self.owner, |_, _, _| ());
            }
            fn register_area(&mut self, _: u64) {}
            fn file(&mut self) -> impl crate::units::save_prim::FilePrims + crate::units::save_prim::SaveIo {
                struct Unused;
                impl crate::units::save_prim::SaveIo for Unused {
                    fn transfer(&mut self, _: crate::units::save_prim::Primitive<'_>) -> i32 {
                        0
                    }
                }
                impl crate::units::save_prim::FilePrims for Unused {
                    fn read_bytes(&mut self, _: &mut [u8], _: &mut u32) -> i32 {
                        0
                    }
                    fn write_bytes(&mut self, _: &[u8], _: &mut u32) -> i32 {
                        0
                    }
                }
                Unused
            }
            fn read_towns<R>(&self, player: u64, read: impl FnOnce(&[u64]) -> R) -> R {
                self.owner
                    .inspect(|w| read(&w.player_by_handle(player).unwrap().lists.as_ref().unwrap()[PlayerList::Towns]))
            }
            fn edit_towns(&mut self, player: u64, edit: impl FnOnce(&mut Vec<u64>)) {
                self.owner.update(|w| {
                    edit(&mut w.player_by_handle_mut(player).unwrap().lists.as_mut().unwrap()[PlayerList::Towns]);
                });
            }
        }

        let setup = |town_val: u32, herd_young: i32, allowed: bool| {
            let cell = Owner(std::sync::Mutex::new(crate::World::new()));
            let owner: &dyn GameWorld = &cell;
            let slot = crate::ids::PlayerId::new(1).unwrap();
            let (player, tree, node) = owner.update(|w| {
                let source = w.tech_mut().global_tree();
                w.tech_mut().grow_epochs(source, 1);
                let tree = w.tech_mut().create_player_tree(None);
                w.tech_mut().grow_epochs(tree, 1);
                let epoch = w.tech().tree_fields(tree).epochs()[0];
                let node = w.tech_mut().new_node(false);
                let data = w.tech_mut().new_data();
                w.tech_mut().data_mut(data).unwrap().fields.mID = 77;
                w.tech_mut().fields_mut(node).mData = Some(data);
                w.tech_mut().fields_mut(node).mIsAllowed = allowed;
                w.tech_mut().index_database_node(epoch, 0, node);

                let mut pl = Box::new(crate::world::Player::new());
                pl.rts.mPlayerID = 1;
                pl.objects.mTechnologies = Some(tree);
                pl.lists = Some(Box::default());
                pl.lists.as_mut().unwrap()[PlayerList::Towns] = vec![TOWN_A, TOWN_B];
                pl.lists.as_mut().unwrap()[PlayerList::Herds] = vec![HERD];
                let handle = pl.as_handle();
                w.set_player(slot, pl);

                w.towns_mut().insert_town_for_test(TOWN_A, handle);
                w.towns_mut().insert_town_for_test(TOWN_B, handle);
                w.towns_mut().get_mut(TOWN_A).unwrap().town.mValue = town_val;
                w.towns_mut().get_mut(TOWN_B).unwrap().town.mValue = town_val + 1;
                w.areas_mut().insert_herd_for_test(HERD, 9);
                w.areas_mut().herd_fields_mut(HERD).unwrap().mNumYoung = herd_young;
                (handle, tree, node)
            });
            (cell, player, tree, node)
        };

        let (first, p1, tree1, node1) = setup(10, 2, false);
        let (second, p2, tree2, node2) = setup(80, 7, true);
        assert_eq!((tree1, node1), (tree2, node2));
        let owner1: &dyn GameWorld = &first;
        let owner2: &dyn GameWorld = &second;
        let groups1 = crate::units::group_host::GameGroups::for_owner(owner1);
        let groups2 = crate::units::group_host::GameGroups::for_owner(owner2);

        // Re-entrant AreaEdit + tech allow/obsolete + TownSplit staging/reorder in `first` never leak into `second`.
        AreaEdit::<EeHerdFields>::TimedUpdate(HERD).run_in(
            crate::units::group_host::GroupWorld::world_owner(&groups1),
            |_, outer, _| {
                outer.mBirthTimer = 1234;
                // Re-entry during AreaEdit callback succeeds cleanly because the arena borrow was released.
                AreaEdit::<EeTownFields>::Update(TOWN_A)
                    .run_in(crate::units::group_host::GroupWorld::world_owner(&groups1), |_, town, _| town.mValue = 55);
                crate::units::group_host::GroupWorld::world_owner(&groups1).update(|w| {
                    let resolved = w.tech().tree_get(tree1, 77).unwrap();
                    assert!(!w.tech().is_obsolete(resolved));
                    w.tech_mut().fields_mut(resolved).mIsAllowed = true;
                });
            },
        );
        assert_eq!(
            crate::units::group_host::GroupWorld::world_owner(&groups2).inspect(|w| w
                .towns()
                .get(TOWN_A)
                .unwrap()
                .town
                .mValue),
            80
        );

        let mut split = TownSplit::new(OwnerSplit { owner: owner1, player: p1 });
        split.reorder(0, &[1, 0]);
        let saved = crate::units::town_save::SavedTown {
            id: 99,
            hull: Vec::new(),
            counters: [300, 1, 0, 0, 0, 0, 4, 256],
            near_water: true,
            near_map_edge: false,
            continent: 3,
            area: vec![1],
        };
        assert!(split.stage(0, &saved));
        split.commit(0);

        // Illegal nested borrow inside an active `inspect` still traps and releases cleanly.
        let nested = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            owner1.inspect(|_| owner1.update(crate::World::note_tick));
        }));
        assert!(nested.is_err());

        assert_eq!(
            owner1.inspect(|w| (
                w.towns().get(TOWN_A).unwrap().town.mValue,
                w.areas().herd_fields(HERD).unwrap().mBirthTimer,
                w.areas().herd_fields(HERD).unwrap().mNumYoung,
                w.tech().fields(node1).mIsAllowed,
                w.player_by_handle(p1).unwrap().lists.as_ref().unwrap()[PlayerList::Towns].len(),
            )),
            (55, 1234, 2, true, 3)
        );
        assert_eq!(
            owner2.inspect(|w| (
                w.towns().get(TOWN_A).unwrap().town.mValue,
                w.areas().herd_fields(HERD).unwrap().mBirthTimer,
                w.areas().herd_fields(HERD).unwrap().mNumYoung,
                w.tech().fields(node2).mIsAllowed,
                w.player_by_handle(p2).unwrap().lists.as_ref().unwrap()[PlayerList::Towns].clone(),
            )),
            (80, 0, 7, true, vec![TOWN_A, TOWN_B])
        );
    }
}

#[test]
fn repatrol_uses_the_points_patrol_and_rejects_a_recycled_route() {
    use crate::units::patrol_group::EeUnitsPatrolGroup;
    use crate::world::Unit;
    let mut world = crate::World::new();
    let mut owner = Box::new(crate::world::Player::new());
    let town = world.towns_mut().alloc_town(owner.as_handle()).1;
    let (id, member) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let (point_id, point) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let route = world.patrol_groups_mut().alloc(EeUnitsPatrolGroup::for_test(vec![point]));
    let point_route = world.patrol_groups_mut().alloc(Default::default());
    world.units_mut().get_mut(point_id).unwrap().complex.mPatrolGroup = Some(point_route);
    world.towns_mut().get_mut(town).unwrap().town.mPatrolGroup = Some(route);
    owner.lists = Some(Box::default());
    owner.lists.as_mut().unwrap()[PlayerList::Repatrol].push(member);
    let player = world.register_unplaced_player(owner);
    assert_eq!(repatrol_unit(&world, player, 0), Some(member));
    assert_eq!(repatrol_point(&world, town, member), Some((point, point_route.to_raw())));
    world.units_mut().get_mut(id).unwrap().complex.mIsDisabled = true;
    assert_eq!(repatrol_unit(&world, player, 0), None);
    world.patrol_groups_mut().remove_raw(route.to_raw()).unwrap();
    let replacement = world.patrol_groups_mut().alloc(EeUnitsPatrolGroup::for_test(vec![point]));
    assert_ne!(route, replacement);
    assert_eq!(repatrol_point(&world, town, member), None);
}
