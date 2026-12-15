//! The live placement and resource centre host. Host methods read the
//! simulation's typed records and return owned values to the search.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast)]
#![allow(clippy::too_many_arguments)]

use super::events::{self as ev, PlayerHost};
use super::fields::EeCpFields;
use super::file::SaveFile;
use super::lists;
use super::place_capture as pc;
use super::place_host::AreaSite;
use super::place_host::{EeCpUnitInfo, PlaceHost, Rect, RectFilter, Tile};
use super::placement::{self as pl, EeCpPlaceResult, EeCpPlacement};
use super::Selection;
impl Selection for AreaSite {
    type Matched<'w> = (Tile, i32);
    fn select_in(self, world: &crate::World) -> Option<(Tile, i32)> {
        match self {
            Self::Unit(unit) => {
                // Stale center entries used the default unit tile (0,0).
                let tile = crate::world::UnitView::from_world_handle(world, unit).map_or([0, 0], |u| {
                    let (x, y) = u.tile_xy();
                    [x as i32, y as i32]
                });
                Some((tile, 1))
            }
            Self::Footprint(class, tile) => Some((tile, pw::SiteClass(class).select_in(world)?.fields.mTileSize)),
        }
    }
}

/// What the C++ hands every call: the computer player and its placement.
#[derive(Clone)]
pub struct EeCpPlaceCtx {
    pub(crate) publication: crate::world::view::WorldPublication,
    pub(crate) session: std::sync::Arc<crate::ai::Session>,
    /// the `EEComputerPlayer*` (its `EEPlayer*`: the first base)
    pub player: u64,
    /// `mPlayerID`
    pub player_id: u32,
    /// owned placement object (`None`: no placement)
    pub placement: Option<std::sync::Arc<super::placement::EeCpPlacementObj>>,
    /// `EESimCaptureRecord::Active()`: the tile lists go through the noted entry points (their TEST ONLY notes)
    pub capture: bool,
}

impl EeCpPlaceCtx {
    pub(crate) fn lobby_options(&self) -> crate::app::options_fields::EeAppOptionsFields {
        self.publication.clone().read().view().map(|world| *world.lobby_options().get()).unwrap_or_default()
    }
    pub(crate) fn game_options(&self) -> crate::app::options_fields::EeAppOptionsFields {
        self.publication.clone().read().view().map(|world| *world.game_options().get()).unwrap_or_default()
    }

    /// Keep references inside a single world borrow. Resolve again after any
    /// engine callback, since it can replace the player or its lists.
    pub(crate) fn read_fields_in<R>(
        &self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        read: impl FnOnce(&EeCpFields) -> R,
    ) -> R {
        owner
            .inspect(|world| {
                crate::units::player::with_player_in(world, self.player, |p| {
                    read(&p.computer().expect("computer player").fields)
                })
            })
            .expect("registered player")
    }

    pub(crate) fn read_fields<R>(&self, read: impl FnOnce(&EeCpFields) -> R) -> R {
        self.read_fields_in(&crate::astar::world_view::RegisteredWorld, read)
    }

    pub(crate) fn edit_fields_in<R>(
        &self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        edit: impl FnOnce(&mut EeCpFields) -> R,
    ) -> R {
        owner
            .update(|world| {
                crate::units::player::with_player_mut_in(world, self.player, |p| {
                    edit(&mut p.computer_mut().expect("computer player").fields)
                })
            })
            .expect("registered player")
    }

    pub(crate) fn edit_fields<R>(&self, edit: impl FnOnce(&mut EeCpFields) -> R) -> R {
        self.edit_fields_in(&crate::astar::world_view::RegisteredWorld, edit)
    }

    pub(crate) fn center_handles_in(&self, owner: &dyn crate::world::game_hooks::GameWorld) -> Vec<u64> {
        self.read_fields_in(owner, |r| r.lists().handles().collect())
    }

    /// The record's centres' handles, in order (taken before the forwarders run).
    pub fn center_handles(&self) -> Vec<u64> {
        self.center_handles_in(&crate::astar::world_view::RegisteredWorld)
    }
    /// Reads or writes the placement's town centre tile (`None` when the player has no placement).
    pub(crate) fn town_tile(&self) -> Option<Tile> {
        self.town_access(None)
    }
    pub(crate) fn town_access(&self, set: Option<(usize, i32)>) -> Option<Tile> {
        let p = self.placement.as_ref()?;
        if let Some((k, v)) = set {
            p.town[k].store(v, std::sync::atomic::Ordering::Relaxed);
        }
        Some(p.town_tile())
    }
    pub(crate) fn set_town_tile(&self, t: Tile) {
        self.town_access(Some((0, t[0])));
        self.town_access(Some((1, t[1])));
    }
}

use super::{place_world as pw, Owner};
use crate::astar::{cm_queries::CmArea, world_view::registered as cm};

struct Game<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    ctx: &'a EeCpPlaceCtx,
    scopes: Vec<Option<pc::EeCpPlaceScope>>,
    #[allow(clippy::vec_box)]
    pending_centers: Vec<Box<lists::CpCenter>>,
}

impl<'a> Game<'a> {
    fn ctx(&self) -> &EeCpPlaceCtx {
        self.ctx
    }
    fn select<S: Selection, R>(
        &self,
        sel: S,
        read: impl for<'w> FnOnce(&'w crate::World, S::Matched<'w>) -> R,
    ) -> Option<R> {
        self.owner.inspect(|world| sel.select_in(world).map(|matched| read(world, matched)))
    }
    fn read_unit<R>(
        &self,
        key: impl Into<super::UnitKey>,
        read: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R,
    ) -> Option<R> {
        self.owner.inspect(|world| super::read_unit_in(world, key, read))
    }
    fn town_slot(&self, set: Option<Tile>) -> Tile {
        if let Some(t) = set {
            self.ctx().set_town_tile(t);
            t
        } else {
            self.ctx().town_tile().expect("ee_sim::cp: placement town tile")
        }
    }
    fn capture(&self) -> bool {
        self.ctx().capture
    }
}

impl PlaceHost for Game<'_> {
    fn player_id(&mut self) -> u32 {
        self.ctx().player_id
    }
    fn player_handle(&mut self) -> u64 {
        self.ctx().player
    }
    fn epoch(&mut self) -> i32 {
        self.select(Owner::Player(self.ctx.player), |w, p| {
            p.objects.mTechnologies.and_then(|id| w.tech().tree(id)).map_or(0, |tree| tree.mCurrentEpoch as i32)
        })
        .unwrap_or_default()
    }
    fn drop_off_distance(&mut self) -> i32 {
        self.ctx().read_fields_in(self.owner, |r| r.mDropOffDistance) as i32
    }
    fn tower_spacing(&mut self) -> f32 {
        self.ctx().read_fields_in(self.owner, |r| r.mTowerSpacing)
    }
    fn town(&mut self) -> Tile {
        self.town_slot(None)
    }
    fn set_town(&mut self, t: Tile) {
        self.town_slot(Some(t));
    }
    fn passability(&mut self) -> i32 {
        crate::units::player_body::citizen_passability(&mut crate::units::group_host::GameGroups, self.ctx.player)
            as i32
    }
    fn range(&mut self, class: i32) -> f32 {
        Owner::Player(self.ctx.player).upgrade(class, |u| u.fields.mRange)
    }
    fn tech_kind(&mut self, id: i32) -> Option<i32> {
        super::player_world::tech_kind(self.ctx.player, id)
    }
    fn has_pathfinding(&mut self) -> bool {
        crate::units::player_civ::has_power(
            self.ctx.player as usize,
            crate::tech_consts::EECivPowerID::kCivPowerPathfinding as i32,
        )
    }
    fn claim_range_on(&mut self) -> bool {
        self.ctx.session.switches().claim_range_on(self.ctx().player_id as u64)
    }
    fn claim_range(&mut self) -> i32 {
        crate::ai::personality::CLAIM_RANGE as i32
    }
    fn owned_placements(&mut self) -> Vec<super::place_host::OwnedPlacement> {
        self.select(Owner::Player(self.ctx.player), pw::owned_placements_in).unwrap_or_default()
    }
    fn own_units(&mut self) -> Vec<u64> {
        Owner::Player(self.ctx.player).units().unwrap_or_default()
    }
    fn units_of_type(&mut self, unit_type: i32, player_id: u32, units: &mut Vec<u64>) {
        crate::units::uu_ffi::player_units_of_type(unit_type, player_id as i32, units);
    }
    fn nature_units(&mut self) -> Option<Vec<u64>> {
        Owner::Slot(0).units()
    }
    fn dock_inputs(&mut self, class: i32) -> Option<super::place_host::DockInputs> {
        use super::place_host::{existing_docks, DockInputs};
        self.select((pw::SiteClass(class), Owner::Slot(0)), |world, (dock, gaia)| {
            let nature =
                crate::world::PlayerView::from_player(gaia).units_in(world).map(|unit| unit.handle()).collect();
            let docks = Owner::Player(self.ctx.player)
                .select_in(world)
                .map(|owner| existing_docks(class, pw::owned_placements_in(world, owner)))
                .unwrap_or_default();
            DockInputs { nature, docks, size: dock.fields.mTileSize }
        })
    }
    fn runway_end(&mut self, airport: u64) -> (u32, Tile) {
        self.select(super::UnitKey::Handle(airport), |world, id| {
            super::place_host::runway(airport, |handle| {
                let view = if handle == airport {
                    crate::world::UnitView::from_world_id(world, id)
                } else {
                    crate::world::UnitView::from_world_handle(world, handle)
                };
                view.map(|unit| pw::unit_info_in(world, unit)).unwrap_or_default()
            })
        })
        .unwrap_or_default()
    }
    fn towns(&mut self) -> Vec<Option<(u16, Tile)>> {
        self.select(Owner::Player(self.ctx.player), pw::towns_in).unwrap_or_default()
    }
    fn centers(&mut self) -> Vec<u64> {
        self.ctx().center_handles_in(self.owner)
    }
    fn center_units(&mut self, center: u64) -> Vec<u32> {
        if center == 0 {
            return Vec::new();
        }
        self.with_center(center, |c| c.units.clone())
    }
    fn center_unit(&mut self, center: u64) -> u32 {
        if center == 0 {
            return u32::MAX;
        }
        self.with_center(center, |c| c.main)
    }
    fn center_active(&mut self, center: u64) -> bool {
        self.with_center(center, |c| c.active)
    }
    fn center_set_order(&mut self, center: u64, ids: &[u32]) {
        self.with_center(center, |c| {
            for (slot, &id) in c.units.iter_mut().zip(ids) {
                *slot = id;
            }
        });
    }
    fn center_clear_units(&mut self, center: u64) {
        self.with_center(center, |c| c.units.clear());
    }
    fn center_add_unit(&mut self, center: u64, unit: u64) {
        lists::add_unit(self, center, unit);
    }
    fn center_restore_main(&mut self, center: u64, id: u32) -> i32 {
        if id as i32 != -1 {
            let u = self.world_complex_unit(id);
            let handle = if u != 0 { self.unit_handle(u) } else { lists::EE_CP_LISTS_NONE };
            self.with_center(center, |c| c.main = handle);
            let main = self.resolve(handle);
            if main != 0 {
                self.unit_reference(main);
            } else {
                return 3;
            }
        } else {
            self.with_center(center, |c| c.main = lists::EE_CP_LISTS_NONE);
        }
        0
    }
    fn with_center_mut(&mut self, center: u64, f: &mut dyn FnMut(&mut lists::CpCenter)) {
        if let Some(c) = self.pending_centers.iter_mut().find(|cc| lists::center_addr(cc) == center) {
            f(c);
            return;
        }
        self.ctx().edit_fields_in(self.owner, |r| {
            if let Some(c) = r.lists_mut().center_mut(center) {
                f(c);
            }
        });
    }
    fn unit_reference(&mut self, unit: u64) {
        crate::units::unit_calls::shims::reference(unit as usize);
    }
    fn unit_dereference(&mut self, unit: u64) {
        crate::units::unit_calls::shims::dereference(unit as usize);
    }
    fn unit_handle(&mut self, unit: u64) -> u32 {
        self.unit(unit).id
    }
    fn world_complex_unit(&mut self, id: u32) -> u64 {
        self.owner
            .inspect(|world| crate::units::player_units::UnitQuery::WorldComplex(id).resolve(world))
            .unwrap_or_default()
    }
    fn scope_open(&mut self, method: u32) -> u64 {
        let Some(s) =
            pc::scope_begin_in(self.owner, &self.ctx().session.shared.recording, self.ctx().player, method, false)
        else {
            return 0;
        };
        self.scopes.push(Some(s));
        self.scopes.len() as u64
    }
    fn scope_on(&mut self, scope: u64) -> bool {
        scope != 0
    }
    fn scope_word(&mut self, scope: u64, word: u32) {
        if let Some(Some(s)) = scope.checked_sub(1).and_then(|i| self.scopes.get_mut(i as usize)) {
            s.word(word);
        }
    }
    fn scope_unit(&mut self, scope: u64, unit: u64) {
        let owner = self.owner;
        if let Some(Some(s)) = scope.checked_sub(1).and_then(|i| self.scopes.get_mut(i as usize)) {
            s.record_unit_in(owner, unit);
        }
    }
    fn scope_close(&mut self, scope: u64) {
        let s = scope.checked_sub(1).and_then(|i| self.scopes.get_mut(i as usize)).and_then(Option::take);
        pc::scope_end_in(self.owner, s, false);
    }
    fn has_player0(&mut self) -> bool {
        self.select(Owner::Slot(0), |_, _| ()).is_some()
    }
    fn resolve(&mut self, id: u32) -> u64 {
        if id == crate::units::host::EE_UNIT_ID_NONE {
            return 0;
        }
        self.select(pw::Grid, |world, _| crate::units::ffi::UnitLookup::Live.resolve_in(world, id) as u64).unwrap_or(0)
    }
    fn world_unit(&mut self, id: u32) -> u64 {
        self.owner
            .inspect(|world| crate::units::player_units::UnitQuery::WorldId(id).resolve(world))
            .unwrap_or_default()
    }
    fn unit(&mut self, unit: u64) -> EeCpUnitInfo {
        if unit == 0 {
            return EeCpUnitInfo::default();
        }
        self.read_unit(unit, pw::unit_info_in).unwrap_or_default()
    }
    fn within_drop_distance(&mut self, site: u64, ids: &[u32], area: f32) -> bool {
        use crate::units::unit_geom::{distance_squared_y_first, physical_xy, target_xy};
        self.select(super::UnitKey::Handle(site), |world, id| {
            let from = physical_xy(world.units().get(id));
            ids.iter().any(|&id| {
                let target = crate::units::ffi::resolve_unit_in(world, id);
                distance_squared_y_first(from, target_xy(world, target)) < area
            })
        })
        .unwrap_or(false)
    }
    fn class_count(&mut self) -> u32 {
        self.select(pw::Grid, |_, grid| grid.classes.len() as u32).unwrap_or_default()
    }
    fn class_exists(&mut self, class: i32) -> bool {
        self.select(pw::SiteClass(class), |_, _| ()).is_some()
    }
    fn class_tile_size(&mut self, class: i32) -> i32 {
        self.select(pw::SiteClass(class), |_, c| c.fields.mTileSize).unwrap_or_default()
    }
    fn can_stand(&mut self, class: i32, tile: Tile) -> bool {
        self.select(pw::Grid, |_, grid| grid.walkable(class)(tile)).unwrap_or_default()
    }
    fn border_open(&mut self, builder: i32, tiles: &[Tile], site: bool) -> bool {
        self.select(pw::Grid, |_, grid| pl::border_passes(tiles, site, grid.walkable(builder))).unwrap_or_default()
    }
    fn class_technology(&mut self, class: i32) -> i32 {
        self.select(pw::SiteClass(class), |_, c| c.fields.mTechnology).unwrap_or_default()
    }
    fn map_flags(&mut self) -> Option<u32> {
        self.select(pw::Grid, |_, grid| grid.map.map(|m| m.fields.mMapCharacteristics)).flatten()
    }
    fn tile_terrain(&mut self, t: Tile) -> Option<i32> {
        self.select(pw::Grid, |_, grid| grid.terrain(t)).flatten()
    }
    fn tile_free(&mut self, t: Tile) -> Option<bool> {
        self.select(pw::Grid, |_, grid| Some(pw::tile_in(grid.map?, t)?.units().is_empty())).flatten()
    }
    fn is_edge(&mut self, t: Tile) -> bool {
        crate::units::uu::UuHost::is_edge_tile(&mut crate::units::uu_host::Game, t[0], t[1])
    }
    fn largest_continent(&mut self, kind: i32) -> i32 {
        cm().largest_continent(kind)
    }
    fn continent_from_id(&mut self, id: u16) -> u64 {
        crate::astar::world_view::cm()
            .and_then(|r| {
                r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize].get(id as usize).copied()
            })
            .unwrap_or(0)
    }
    fn continent_by_id(&mut self, id: u16) -> u64 {
        self.continent_from_id(id)
    }
    fn continent_at(&mut self, t: Tile) -> u64 {
        cm().continent_at(t[0], t[1])
    }
    fn continent_id(&mut self, continent: u64) -> u16 {
        crate::astar::objects::with_continent(continent, |c| c.id).unwrap_or(0)
    }
    fn continent_flag(&mut self, a: u16, b: u16) -> bool {
        cm().adjacent(a as usize, b as usize)
    }
    fn shore_next_to(&mut self, continent: u64, id: u16, tiles: &mut Vec<Tile>) {
        let shore = self.shore_tiles(continent);
        let manager = crate::astar::world_view::cm();
        pw::append_shore(tiles, shore, id, |[x, y], neighbor| {
            manager.is_some_and(|r| crate::astar::cm_queries::is_next_to_area(r, x, y, neighbor))
        });
    }
    fn shore_tiles(&mut self, continent: u64) -> Vec<Tile> {
        crate::astar::objects::with_continent(continent, |c| {
            c.lists().map_or(&[][..], |l| l.shore()).iter().map(|p| [p.x, p.y]).collect()
        })
        .unwrap_or_default()
    }
    fn hull_center(&mut self, area: u64, _choke: bool) -> Tile {
        let c = crate::astar::objects::with_area(area, |a, _| a.hull_center).unwrap_or_default();
        [c.x, c.y]
    }
    fn are_connected(&mut self, a: u64, b: u64, flags: i32) -> bool {
        crate::astar::cm_queries::are_connected(a, b, flags)
    }
    fn tile_continent(&mut self, t: Tile) -> u16 {
        cm().region_id(t[0], t[1], 2)
    }
    fn unit_continent(&mut self, unit: u64) -> u16 {
        cm().unit_region_id(unit, 2)
    }
    fn continent_id_at(&mut self, t: Tile) -> u16 {
        cm().continent_id_at(t[0], t[1])
    }
    fn choke_at(&mut self, t: Tile) -> bool {
        cm().area_at(CmArea::ChokePoint, t[0], t[1]) != 0
    }
    fn hill_at(&mut self, t: Tile) -> bool {
        cm().area_at(CmArea::Hill, t[0], t[1]) != 0
    }
    fn path_area_at(&mut self, t: Tile) -> u64 {
        cm().area_at(CmArea::PathArea, t[0], t[1])
    }
    fn unit_path_area(&mut self, unit: u64) -> u64 {
        cm().unit_area_at(CmArea::PathArea, unit)
    }
    fn choke_points(&mut self, id: u16) -> Vec<u64> {
        let mut result = Vec::new();
        if let Some(r) = crate::astar::world_view::cm() {
            crate::astar::cm_queries::choke_points(r, id, true, &mut result);
        }
        result
    }
    fn hull_bounds(&mut self, area: u64) -> Rect {
        let b = crate::astar::objects::with_area(area, |a, _| a.hull_bounds).unwrap_or_default();
        Rect { left: b.left, top: b.top, right: b.right, bottom: b.bottom }
    }
    fn choke_point_tiles(&mut self, choke: u64, tiles: &mut Vec<Tile>) {
        *tiles = crate::astar::cm_io::area_tile_points(choke).into_iter().map(|p| [p.x, p.y]).collect();
    }
    fn block_takes(&mut self, unit_type: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
        crate::units::uu_ffi::ee_units_uu_block_takes(self.ctx().player, unit_type, x, y, w, h, 0) != 0
    }
    fn facing_quarter(&mut self, t: Tile) -> i32 {
        crate::units::ucn_noted::facing_quarter(t[0], t[1]) as i32
    }
    fn site_threat(&mut self, t: Tile) -> bool {
        crate::ai::next_game::next_site_threat(
            std::ptr::with_exposed_provenance_mut(self.ctx.player as usize),
            t[0],
            t[1],
            false,
        )
        .0 != 0
    }
    fn tile_unit_of_type(&mut self, t: Tile, unit_type: i32) -> bool {
        crate::units::uu_ffi::ee_units_uu_tile_unit_of_type(t[0], t[1], unit_type as u32) != 0
    }
    fn units_in_rect(&mut self, rect: Rect, filter: RectFilter, units: &mut Vec<u64>) {
        let bounds = (rect.left, rect.top, rect.right, rect.bottom);
        if filter == RectFilter::Any {
            crate::units::uu_ffi::collect_units(bounds, units);
        } else {
            self.select(pw::Grid, |_, grid| {
                grid.houses(bounds, self.ctx.player, filter == RectFilter::LiveHouse, units)
            });
        }
    }
    fn random(&mut self, max: i32) -> i32 {
        self.ctx.session.shared.random.generate_int(0, max)
    }
    fn space_dock_open(&mut self, t: Tile) -> bool {
        crate::units::uu_cloak::space_dock_site_open(
            &mut crate::units::uu_cloak::game::Game,
            t[0],
            t[1],
            self.ctx.player,
        )
    }
    fn sort_order(&mut self, keys: &[i64]) -> Vec<usize> {
        super::place_world::sort_order(keys).into_iter().map(|i| i as usize).collect()
    }
    fn has_area_effect(&mut self, kind: i32, site: AreaSite, player: u32) -> bool {
        let Some(((tile, size), areas)) = self.select(site, |world, footprint| {
            (
                footprint,
                self.ctx.session.shared.areas.search_in(
                    world,
                    crate::tech::area_records::Search::Effect(kind),
                    player,
                    None,
                ),
            )
        }) else {
            return false;
        };
        super::place_host::effect_in_square(tile, size, |x, y| {
            areas.find(ee_base::math::types::Ge2DPoint { x: x as f32, y: y as f32 }).is_some()
        })
    }
    fn morale_radius(&mut self, unit: u64) -> Option<f32> {
        let records = &self.ctx.session.shared.areas;
        let effect = pw::morale_effect(unit, records)?;
        Some(records.radius(effect.raw()))
    }
    fn morale_recount(&mut self, unit: u64) -> Option<(i32, i32, f32)> {
        let records = &self.ctx.session.shared.areas;
        let effect = pw::morale_effect(unit, records)?;
        records.mark_dirty(effect.raw());
        records.recount(effect);
        Some((records.level(effect.raw()), records.max_level(effect.raw()), records.radius(effect.raw())))
    }
    fn effect_templates(&mut self, class: i32) -> [u32; 4] {
        Owner::Player(self.ctx.player).upgrade(class, |u| u.fields.mAreaEffectTemplates.map(|id| id as u32))
    }
    fn template_radius(&mut self, template: u32) -> f32 {
        self.ctx.session.shared.areas.template_radius(template)
    }
    // the tile lists: the pure math, or the noted entry points (the same Rust) while the capture records
    fn square_ring_tiles(&mut self, t: Tile, radius: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::square_ring_tiles(
                Some(&self.ctx.session.shared.recording),
                t[0],
                t[1],
                radius,
            );
        }
        crate::units::uu_tiles::square_ring_tiles(t[0], t[1], radius)
    }
    fn square_block_ring(&mut self, t: Tile, size: i32, tiles: &mut Vec<Tile>) {
        if self.capture() {
            crate::units::uu_ffi::block_ring(
                Some(&self.ctx.session.shared.recording),
                1,
                t[0],
                t[1],
                size,
                size,
                tiles,
                false,
                true,
            );
            return;
        }
        *tiles = super::place_host::square_block_ring_all(t[0], t[1], size);
    }
    fn square_ring(&mut self, t: Tile, w: i32, h: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::square_ring(
                Some(&self.ctx.session.shared.recording),
                t[0],
                t[1],
                w,
                h,
                false,
            );
        }
        crate::units::uu_tiles::square_ring(t[0], t[1], w, h)
    }
    fn side_tiles(&mut self, t: Tile, size: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::square_ring(
                Some(&self.ctx.session.shared.recording),
                t[0],
                t[1],
                size,
                size,
                true,
            );
        }
        crate::units::uu_tiles::square_ring(t[0], t[1], size, size)
    }
    fn corner_tiles(&mut self, t: Tile, size: i32) -> Vec<Tile> {
        if self.capture() {
            return crate::units::uu_ffi::ring_corners(
                Some(&self.ctx.session.shared.recording),
                1,
                t[0],
                t[1],
                size,
                size,
                true,
            );
        }
        super::place_host::corner_tiles_all(t[0], t[1], size)
    }
    fn tiles_in_radius(&mut self, t: Tile, radius: u32, inclusive: bool, tiles: &mut Vec<Tile>) {
        if self.capture() {
            crate::units::uu_ffi::tiles_in_radius(
                Some(&self.ctx.session.shared.recording),
                t[0],
                t[1],
                radius,
                inclusive,
                tiles,
            );
            return;
        }
        crate::units::uu_tiles::tiles_in_radius(t[0], t[1], radius, inclusive, tiles)
    }
}

impl PlayerHost for Game<'_> {
    fn with_fields<R>(&mut self, f: impl FnOnce(&mut EeCpFields) -> R) -> R {
        self.ctx().edit_fields_in(self.owner, f)
    }
    fn behavior_float(&mut self, i: i32) -> f32 {
        ee_data::tables::cp_behavior(i as usize).mFloatValue
    }
    fn base_population_limit(&mut self) -> i32 {
        super::player_world::base_population_limit(self.ctx.player)
    }
    fn is_deathmatch(&mut self) -> bool {
        super::player_game::is_deathmatch(&self.ctx.game_options())
    }
    fn cheat_on(&mut self, cheat: i32) -> bool {
        self.ctx.session.switches().cheat_on(self.ctx().player_id as u64, self.ctx.lobby_options().mDifficulty, cheat)
    }
    fn retirement_epoch(&mut self) -> Option<i32> {
        self.select(Owner::Player(self.ctx.player), |w, p| {
            if crate::world::WorldView::from_world(w).is_some_and(|v| v.loading_saved_game()) {
                return None;
            }
            Some(p.objects.mTechnologies.and_then(|id| w.tech().tree(id)).map_or(0, |tree| tree.mCurrentEpoch))
        })
        .flatten()
    }
    fn human_players(&mut self, roster: super::events::HumanRoster) -> super::events::PopulationPolicy {
        use crate::app::teams_ffi::{contains_in, count_in, has_enough_wonders_in};
        self.select(Owner::Player(self.ctx.player), |w, owner| {
            roster.resolve(
                &owner.computer().expect("computer player").fields,
                |player| (0..count_in(w)).any(|team| !contains_in(w, team, player) && has_enough_wonders_in(w, team)),
                || super::place_world::human_players_in(w, super::player_game::player_count(w)),
            )
        })
        .expect("registered player")
    }
    fn player_population(&mut self, player: u64) -> i32 {
        super::player_world::total_population(player, true, true) as i32
    }
    fn path_area_id(&mut self, t: Tile) -> u16 {
        let area = crate::astar::world_view::cm()
            .map_or(0, |r| r.area_at(crate::astar::cm_queries::CmArea::PathArea, t[0], t[1]));
        if area == 0 {
            return 0;
        }
        crate::astar::objects::with_path_area(area, |a| a.id).unwrap_or(0)
    }
    fn unit_continent_at(&mut self, unit: u64) -> u64 {
        crate::astar::world_view::registered().unit_continent_at(unit)
    }
    fn center_create(&mut self, unit: u64) -> u64 {
        let c = lists::create(self, unit);
        let addr = lists::center_addr(&c);
        self.pending_centers.push(c);
        addr
    }
    fn center_list(&mut self, center: u64, front: bool) {
        let idx = self
            .pending_centers
            .iter()
            .position(|c| lists::center_addr(c) == center)
            .expect("ee_sim::cp: centre made by center_create");
        let c = self.pending_centers.remove(idx);
        self.ctx().edit_fields_in(self.owner, |r| r.lists_mut().list_center(c, front));
    }
    fn center_is_within(&mut self, center: u64, unit: u64) -> bool {
        lists::is_within_radius(self, center, unit)
    }
    fn center_add(&mut self, center: u64, unit: u64) {
        lists::add_unit(self, center, unit);
    }
    fn center_contains(&mut self, center: u64, unit: u64) -> bool {
        lists::contains(self, center, unit)
    }
    fn center_adopt(&mut self, center: u64, unit: u64) {
        lists::adopt_drop_site(self, center, unit);
    }
    fn center_set_main(&mut self, center: u64, unit: u64) {
        lists::set_unit(self, center, unit);
    }
    fn center_get_center(&mut self, center: u64, tile: &mut Tile) {
        lists::get_center(self, center, tile);
    }
    fn center_set_active(&mut self, center: u64, active: bool) {
        lists::set_active(self, center, active, 0);
    }
    fn centers_sort(&mut self, from: Tile) {
        let centers = self.centers();
        // the original's std::sort by the centres' GetCenter (each with its PLCE record): MSVC's, the same order of ties
        let mut order = centers.clone();
        let owner = self.owner;
        let ctx = self.ctx;
        let key = |c: u64| {
            let mut t = [0i32; 2];
            lists::get_center(&mut game_in(owner, ctx), c, &mut t);
            let (dx, dy) = ((from[0] as i32).wrapping_sub(t[0] as i32), (from[1] as i32).wrapping_sub(t[1] as i32));
            dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
        };
        crate::units::msvc_sort::sort_by(&mut order, |&a, &b| key(a) < key(b));
        // the sort only read the centres
        self.ctx().edit_fields_in(owner, |r| {
            let l = r.lists_mut();
            let mut boxes: Vec<Option<Box<lists::CpCenter>>> =
                std::mem::take(&mut l.centers).into_iter().map(Some).collect();
            for c in order {
                let i = centers.iter().position(|&h| h == c).expect("a sorted centre");
                l.centers.push(boxes[i].take().expect("each centre once"));
            }
        });
    }
    fn favorite_candidates(&mut self, kind: i32, epoch: i32) -> Vec<(i32, i32)> {
        super::player_game::favorite_candidates_in(self.owner, self.ctx(), kind, epoch)
    }
    fn history_push(&mut self, unit_type: u32, epoch: i32) {
        self.ctx().edit_fields_in(self.owner, |r| r.lists_mut().history.push((unit_type as u32, epoch as i32)));
    }
    fn is_epoch(&mut self, id: i32) -> bool {
        super::player_world::is_epoch(id)
    }
    fn unit_is_building(&mut self, unit: u64) -> bool {
        super::player_world::building(
            self.read_unit(unit, |w, u| u.class_in(w).map_or(0, |c| c.category() as u32)).unwrap_or(0),
        )
    }
    fn unit_research(&mut self, unit: u64) -> Vec<i32> {
        self.read_unit(unit, |_, u| {
            let mut out = vec![u.current_research() as i32];
            out.extend((0..u.build_queue_len()).map(|q| u.build_queue_technology(q).unwrap_or(0) as i32));
            out
        })
        .unwrap_or_default()
    }
    fn unit_obsolete(&mut self, unit: u64) -> bool {
        super::player_world::obsolete(unit)
    }
    fn seen_by(&mut self, unit: u64, player: u64) -> bool {
        crate::combat::cg_query::ee_units_cgq_is_seen_by(unit, player, true)
    }
    fn kill(&mut self, unit: u64) {
        crate::units::unit_calls::game::kill(unit, true, false, false);
    }
    fn is_transport(&mut self, unit: u64) -> bool {
        self.read_unit(unit, |w, u| u.class_in(w).is_some_and(|c| c.unit_class().fields.is_transport()))
            .unwrap_or(false)
    }
    fn cargo(&mut self, unit: u64) -> Vec<u64> {
        self.read_unit(unit, |w, u| u.complex_fields().mCargo.iter().map(|&id| w.units().handle_of_opt(id)).collect())
            .unwrap_or_default()
    }
}

impl Game<'_> {
    fn with_center<R>(&mut self, center: u64, f: impl FnOnce(&mut lists::CpCenter) -> R) -> R {
        if let Some(c) = self.pending_centers.iter_mut().find(|cc| lists::center_addr(cc) == center) {
            return f(c);
        }
        self.ctx().edit_fields_in(self.owner, |r| f(r.lists_mut().center_mut(center).expect("live resource centre")))
    }
}

/// The host over a call's context against an explicit simulation owner.
fn game_in<'a>(owner: &'a dyn crate::world::game_hooks::GameWorld, ctx: &'a EeCpPlaceCtx) -> Game<'a> {
    Game { owner, ctx, scopes: Vec::new(), pending_centers: Vec::new() }
}

/// The host over a call's context, and the placement's own data (None: no placement).
fn game(ctx: &EeCpPlaceCtx) -> Game<'_> {
    game_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

/// Runs `f` with the host over `ctx` and its placement state (None when absent).
fn with_state_in<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    f: impl FnOnce(&mut Game<'_>, Option<&mut EeCpPlacement>) -> R,
) -> R {
    let mut h = game_in(owner, ctx);
    let mut guard = ctx.placement.as_ref().map(|p| p.rust.lock().unwrap_or_else(|e| e.into_inner()));
    f(&mut h, guard.as_deref_mut())
}

fn with_state<R>(ctx: &EeCpPlaceCtx, f: impl FnOnce(&mut Game<'_>, Option<&mut EeCpPlacement>) -> R) -> R {
    with_state_in(&crate::astar::world_view::RegisteredWorld, ctx, f)
}

// ---- EECPPlacement's members

pub(super) fn unit_added_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx, unit: u64) {
    with_state_in(owner, ctx, |h, s| {
        if let Some(s) = s {
            pl::unit_added(h, s, unit);
        }
    });
}

/// `UnitAdded`
pub fn unit_added(ctx: &EeCpPlaceCtx, unit: u64) {
    unit_added_in(&crate::astar::world_view::RegisteredWorld, ctx, unit);
}

pub(super) fn placement_reset_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    with_state_in(owner, ctx, |h, s| {
        if let Some(s) = s {
            pl::reset(h, s);
        }
    });
}

/// `Reset`
pub fn placement_reset(ctx: &EeCpPlaceCtx) {
    placement_reset_in(&crate::astar::world_view::RegisteredWorld, ctx);
}

pub(super) fn placement_restore_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) -> i32 {
    with_state_in(owner, ctx, |h, s| match s {
        Some(s) => pl::restore(h, s),
        None => 0,
    })
}

/// `Restore`
pub fn placement_restore(ctx: &EeCpPlaceCtx) -> i32 {
    placement_restore_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn count_own_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx, unit_type: i32) -> i32 {
    pl::count_own(&mut game_in(owner, ctx), unit_type)
}

/// `EECPCountOwn`
pub fn count_own(ctx: &EeCpPlaceCtx, unit_type: i32) -> i32 {
    count_own_in(&crate::astar::world_view::RegisteredWorld, ctx, unit_type)
}

/// `EECPNextPlaceSearch`
#[allow(clippy::too_many_arguments)]
pub fn next_place_search(
    ctx: &EeCpPlaceCtx,
    class: i32,
    mode: pl::PlacementMode,
    x: i32,
    y: i32,
    first: i32,
    last: i32,
    ids: &[i64],
    site: i32,
) -> EeCpPlaceResult {
    with_state(ctx, |h, s| pl::next_place_search(h, s.as_deref(), class, mode, [x, y], first, last, ids, site))
}

/// `EECPGateClass`
pub fn ee_cp_gate_class(epoch: i32) -> i32 {
    pl::gate_class(epoch)
}
/// `EECPWallClass`
pub fn ee_cp_wall_class(epoch: i32) -> i32 {
    pl::wall_class(epoch)
}

// ---- the computer player's lists (cp::lists): made, dropped, the C++'s loops over the centres

/// Release referenced units and centres before retiring the lists and script state.
pub(super) fn release_list_entries_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    let mut h = game_in(owner, ctx);
    let kill = ctx.edit_fields_in(owner, |r| std::mem::take(&mut r.lists_mut().kill));
    for &id in kill.iter().rev() {
        let u = h.resolve(id);
        if u != 0 {
            h.unit_dereference(u);
        }
    }
    let centers = ctx.edit_fields_in(owner, |r| std::mem::take(&mut r.lists_mut().centers));
    lists::delete_centers(&mut h, centers);
}

pub(super) fn centers_delete_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    let centers = ctx.edit_fields_in(owner, |r| std::mem::take(&mut r.lists_mut().centers));
    lists::delete_centers(&mut game_in(owner, ctx), centers);
}

/// `DeleteVectorContents(mResourceCenters)` (`Clear`).
pub fn centers_delete(ctx: &EeCpPlaceCtx) {
    centers_delete_in(&crate::astar::world_view::RegisteredWorld, ctx);
}

pub(super) fn centers_adopt_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx, unit: u64) {
    lists::adopt_by_all(&mut game_in(owner, ctx), &ctx.center_handles_in(owner), unit);
}

/// Every centre's `AdoptDropSite(unit)` (`UnitCompleted`, `UnitsSwapped`; `unit` an `EEUnit*`).
pub fn centers_adopt(ctx: &EeCpPlaceCtx, unit: u64) {
    centers_adopt_in(&crate::astar::world_view::RegisteredWorld, ctx, unit);
}

pub(super) fn centers_release_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx, unit: u64) {
    lists::release_by_all(&mut game_in(owner, ctx), &ctx.center_handles_in(owner), unit);
}

/// Every centre's `ReleaseUnit(unit)` (`UnitTaken`).
pub fn centers_release(ctx: &EeCpPlaceCtx, unit: u64) {
    centers_release_in(&crate::astar::world_view::RegisteredWorld, ctx, unit);
}

pub(super) fn centers_restore_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    version: (u32, u32),
) -> i32 {
    lists::restore_all(&mut game_in(owner, ctx), &ctx.center_handles_in(owner), version.0, version.1)
}

/// Every centre's `Restore` until one fails (`RestoreManagers`): the result.
pub fn centers_restore(ctx: &EeCpPlaceCtx, major: u32, minor: u32) -> i32 {
    centers_restore_in(&crate::astar::world_view::RegisteredWorld, ctx, (major, minor))
}

pub(super) fn center_load_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    f: &mut SaveFile<'_>,
    version: (u32, u32),
) -> i32 {
    let mut h = game_in(owner, ctx);
    let (r, c) = lists::load(&mut h, version.0, version.1, f);
    ctx.edit_fields_in(owner, |r| r.lists_mut().centers.push(c));
    r
}

/// A new centre loaded from the file and listed (`cp::save`'s CENTER_LOAD): the read's result.
pub fn center_load(ctx: &EeCpPlaceCtx, f: &mut SaveFile<'_>, major: u32, minor: u32) -> i32 {
    center_load_in(&crate::astar::world_view::RegisteredWorld, ctx, f, (major, minor))
}

pub(super) fn center_save_at_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    i: usize,
    f: &mut SaveFile<'_>,
    version: (u32, u32),
) -> i32 {
    let mut h = game_in(owner, ctx);
    let c = ctx.read_fields_in(owner, |r| r.lists().handle_at(i));
    lists::save(&mut h, c, version.0, version.1, f)
}

/// Centre `i`'s `Save` (`cp::save`'s CENTER_SAVE).
pub fn center_save_at(ctx: &EeCpPlaceCtx, i: usize, f: &mut SaveFile<'_>, major: u32, minor: u32) -> i32 {
    center_save_at_in(&crate::astar::world_view::RegisteredWorld, ctx, i, f, (major, minor))
}

/// Centre `i`'s main unit (`EEUnit*`, 0 none), active flag and unit count (the next engine's view).
pub fn center_info(ctx: &EeCpPlaceCtx, i: usize) -> [i64; 3] {
    let mut h = game(ctx);
    let (main, active, n) = ctx.read_fields(|r| {
        let c = &r.lists().centers[i];
        (c.main, c.active, c.units.len())
    });
    let main = h.resolve(main);
    [main as i64, i64::from(active), n as i64]
}

/// Centre `i`'s unit `j` (`EEUnit*`, 0 freed).
pub fn center_unit(ctx: &EeCpPlaceCtx, i: usize, j: usize) -> u64 {
    let mut h = game(ctx);
    let id = ctx.read_fields(|r| r.lists().centers[i].units[j]);
    h.resolve(id)
}

/// Centre `i`'s `GetCenter` on a default tile (the next engine's view).
pub fn center_get_center_at(ctx: &EeCpPlaceCtx, i: usize, tile: &mut Tile) {
    let mut h = game(ctx);
    let c = ctx.read_fields(|r| r.lists().handle_at(i));
    lists::get_center(&mut h, c, tile);
}

// ---- EEComputerPlayer's own bodies (ee_sim::cp::events)

pub(super) fn work_out_population_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    ev::work_out_population(&mut game_in(owner, ctx))
}

/// `WorkOutPopulation`
pub fn work_out_population(ctx: &EeCpPlaceCtx) {
    work_out_population_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn regroup_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    ev::regroup(&mut game_in(owner, ctx))
}

/// `Regroup`
pub fn regroup(ctx: &EeCpPlaceCtx) {
    regroup_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn update_groups_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    ev::update_groups(&mut game_in(owner, ctx))
}

/// `UpdateGroups`
pub fn update_groups(ctx: &EeCpPlaceCtx) {
    update_groups_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn choose_favorite_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    domain_kind: i32,
) {
    ev::choose_favorite(&mut game_in(owner, ctx), domain_kind)
}

/// `ChooseFavorite*Type` (`kind`: `EE_CP_FAVORITE_*`)
pub fn choose_favorite(ctx: &EeCpPlaceCtx, kind: i32) {
    choose_favorite_in(&crate::astar::world_view::RegisteredWorld, ctx, kind)
}

pub(super) fn restore_favorites_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    ev::restore_favorites(&mut game_in(owner, ctx))
}

/// RestoreManagers' missing favourites
pub fn restore_favorites(ctx: &EeCpPlaceCtx) {
    restore_favorites_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn choose_civilization_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    epoch: i32,
    waterless: bool,
    space: bool,
) -> Option<&'static [u8]> {
    let index = ev::choose_civilization(&mut game_in(owner, ctx), epoch, waterless, space)?;
    let bytes = ev::CP_CIVILIZATIONS[index].as_bytes();
    Some(bytes.strip_suffix(&[0]).unwrap_or(bytes))
}

/// Selected file name without the table's trailing NUL.
pub fn choose_civilization(ctx: &EeCpPlaceCtx, epoch: i32, waterless: bool, space: bool) -> Option<&'static [u8]> {
    choose_civilization_in(&crate::astar::world_view::RegisteredWorld, ctx, epoch, waterless, space)
}

pub(super) fn retire_obsolete_units_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) {
    ev::retire_obsolete_units(&mut game_in(owner, ctx))
}

/// `EECPRetireObsoleteUnits`
pub fn retire_obsolete_units(ctx: &EeCpPlaceCtx) {
    retire_obsolete_units_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn pending_epoch_in(owner: &dyn crate::world::game_hooks::GameWorld, ctx: &EeCpPlaceCtx) -> i32 {
    ev::pending_epoch(&mut game_in(owner, ctx))
}

/// `EECPPendingEpoch`
pub fn pending_epoch(ctx: &EeCpPlaceCtx) -> i32 {
    pending_epoch_in(&crate::astar::world_view::RegisteredWorld, ctx)
}

pub(super) fn avoids_enemies_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    ctx: &EeCpPlaceCtx,
    unit: u64,
) -> bool {
    ev::avoids_enemies(&mut game_in(owner, ctx), unit)
}

/// `AvoidsEnemies`
pub fn avoids_enemies(ctx: &EeCpPlaceCtx, unit: u64) -> bool {
    avoids_enemies_in(&crate::astar::world_view::RegisteredWorld, ctx, unit)
}
