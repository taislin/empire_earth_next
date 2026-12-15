//! Tile visibility and shared sight changes. Each transition runs in its TSGT capture scope.

#![cfg_attr(test, allow(dead_code))]

use crate::app::sight_capture::{map_recording, Scope, Sight};
use crate::units::dm_body;
use crate::units::tile_sight::{self, SightWorld};
use crate::world::game_hooks::GameWorld;
use crate::world::{PlayerView, WorldRead};

pub(crate) struct Game<'t> {
    pub(crate) token: &'t WorldRead,
}

pub(crate) struct OwnedGame<'t> {
    pub(crate) owner: &'t dyn GameWorld,
    pub(crate) token: &'t WorldRead,
}

pub(super) trait SightScope<'t> {
    fn read_token(&self) -> &'t WorldRead;
    fn world_owner(&self) -> &dyn GameWorld;

    fn notify_minimap(&self, x: i32, y: i32, on: bool) {
        #[cfg(not(test))]
        {
            let Some(map) = self.read_token().view().and_then(|w| w.map()) else { return };
            if let Some(display) = map.as_map().sight_display.as_ref() {
                crate::app::minimap::live::count_cell(display, self.read_token().view(), x, y, on);
            }
        }
        #[cfg(test)]
        let _ = (x, y, on);
    }

    fn show_scope_tile(&mut self, x: i32, y: i32, on: bool) {
        self.notify_minimap(x, y, on);
        let published = self.read_token().view().is_some();
        self.world_owner()
            .update(|w| {
                let source = if published {
                    crate::units::rec::MapSource::terrain(0)
                } else {
                    crate::units::rec::MapSource::Active(0)
                };
                crate::units::rec::MapWrite::Plain(source).edit_in(w, |m| {
                    if on {
                        m.terrain.reference_tile(x as u32, y as u32);
                    } else {
                        m.terrain.dereference_tile(x as u32, y as u32);
                    }
                })
            })
            .expect("sight terrain");
    }
}

impl<'t> SightScope<'t> for Game<'t> {
    fn read_token(&self) -> &'t WorldRead {
        self.token
    }
    fn world_owner(&self) -> &dyn GameWorld {
        &crate::astar::world_view::RegisteredWorld
    }
}

impl<'t> SightScope<'t> for OwnedGame<'t> {
    fn read_token(&self) -> &'t WorldRead {
        self.token
    }
    fn world_owner(&self) -> &dyn GameWorld {
        self.owner
    }
}

impl Game<'_> {
    /// Both visibility paths update the minimap before the matching terrain reference.
    pub(super) fn show_tile(&mut self, x: i32, y: i32, on: bool) {
        self.show_scope_tile(x, y, on);
    }
}

impl<'t, S: SightScope<'t>> SightWorld for S {
    fn tile(&mut self, x: i64, y: i64) -> u64 {
        if let Some(view) = self.read_token().view() {
            return view.map().and_then(|m| m.tile(x, y)).map_or(0, |t| t.handle());
        }
        self.world_owner().inspect(|w| w.map().and_then(|m| m.tile(x, y)).map_or(0, crate::world::Tile::as_handle))
    }
    fn map_size(&mut self) -> i64 {
        if let Some(view) = self.read_token().view() {
            return view.map().map_or(0, |m| m.size());
        }
        self.world_owner().inspect(|w| w.map().map_or(0, crate::world::Map::size))
    }
    fn map_players(&mut self) -> u64 {
        if let Some(view) = self.read_token().view() {
            return view.map().map_or(0, |m| m.player_count());
        }
        self.world_owner().inspect(|w| w.map().map_or(0, crate::world::Map::player_count))
    }
    fn word(&mut self, tile: u64, w: usize) -> u32 {
        if tile == 0 {
            return 0;
        }
        self.world_owner()
            .inspect(|world| {
                let map = world.map_for_tile(tile)?;
                let idx = map.array_index_of_handle(tile)?;
                map.tile_by_array_index(idx as usize)?.visibility_word(w)
            })
            .unwrap_or(0)
    }
    fn set_word(&mut self, tile: u64, w: usize, value: u32) {
        if tile == 0 {
            return;
        }
        self.world_owner().update(|world| {
            if let Some(map) = world.map_mut() {
                if let Some(idx) = map.array_index_of_handle(tile) {
                    if let Some(t) = map.tile_by_array_index_mut(idx as usize) {
                        t.set_visibility_word(w, value);
                    }
                }
            }
        });
    }
    fn player_id(&mut self, player: u64) -> u32 {
        self.world_owner().inspect(|w| w.player_by_handle(player).map_or(0, |p| PlayerView::from_player(p).id()))
    }
    fn shared_los(&mut self, player: u64) -> bool {
        self.world_owner()
            .inspect(|w| w.player_by_handle(player).is_some_and(|p| PlayerView::from_player(p).shared_los()))
    }
    fn enemy(&mut self, player: u64, id: u32) -> u64 {
        self.world_owner()
            .inspect(|w| w.player_by_handle(player).map_or(0, |p| PlayerView::from_player(p).enemy(id as usize)))
    }
    fn allies(&mut self, player: u64) -> usize {
        self.world_owner()
            .inspect(|w| w.player_by_handle(player).map_or(0, |p| PlayerView::from_player(p).allies_len()))
    }
    fn ally(&mut self, player: u64, i: usize) -> u64 {
        self.world_owner()
            .inspect(|w| w.player_by_handle(player).map_or(0, |p| PlayerView::from_player(p).ally_handle(i)))
    }
    fn current_player(&mut self) -> u64 {
        if let Some(view) = self.read_token().view() {
            return view.current_player().map_or(0, |p| p.handle());
        }
        self.world_owner().inspect(|w| {
            crate::world::WorldView::from_world(w).and_then(|v| v.current_player()).map_or(0, |p| p.handle())
        })
    }
    fn world_player(&mut self, i: usize) -> u64 {
        if let Some(view) = self.read_token().view() {
            return view.player(i).map_or(0, |p| p.handle());
        }
        self.world_owner()
            .inspect(|w| u8::try_from(i).ok().and_then(crate::ids::PlayerId::new).map_or(0, |id| w.player_handle(id)))
    }
    fn tile_shown(&mut self, tile: u64, x: i64, y: i64, player: u64) {
        dm_body::tile_shown(
            &mut dm_body::game::Game::for_owner(self.world_owner()),
            tile,
            x as i32 as i64,
            y as i32 as i64,
            player,
        );
    }
    fn tile_hidden(&mut self, tile: u64, player: u64) {
        dm_body::tile_hidden(&mut dm_body::game::Game::for_owner(self.world_owner()), tile, player);
    }
    fn first_sighting(&mut self, player: u64) {
        use crate::units::player_stats::{EE_UNITS_STATS_EDITOR, EE_UNITS_STATS_LOADING, EE_UNITS_STATS_SHUTDOWN};
        if player == 0 {
            return;
        }
        self.world_owner().update(|world| {
            let editor = world.shared.editor.in_editor();
            let state = crate::world::WorldView::from_world(world);
            let flags = if world.shared.shutting_down() {
                EE_UNITS_STATS_SHUTDOWN
            } else if state.as_ref().is_some_and(|v| v.loading_saved_game()) {
                EE_UNITS_STATS_LOADING
            } else if editor && !state.as_ref().is_some_and(|v| v.game_screen_active()) {
                EE_UNITS_STATS_EDITOR
            } else {
                0
            };
            let time = state.map_or(0, |v| v.game_time() as u32);
            if let Some(pl) = world.player_by_handle_mut(player) {
                pl.stats_store.raise(0x18, 1, time, flags);
            }
        });
    }
    fn show(&mut self, on: bool, x: i64, y: i64) {
        self.show_scope_tile(x as i32, y as i32, on);
    }
}

/// Retain the publishing game for the whole change, including changes to
/// allies' visibility. No player reference crosses the callbacks.
pub(super) fn with_player_in(owner: &dyn GameWorld, player: u64, f: impl FnOnce(&mut OwnedGame<'_>)) {
    let publication = owner.inspect(|world| {
        let p = world.player_by_handle(player).map(PlayerView::from_player);
        crate::world::view::WorldPublication::for_player(p)
    });
    let token = publication.read();
    f(&mut OwnedGame { owner, token: &token });
}

pub(super) fn with_player(player: u64, f: impl FnOnce(&mut Game<'_>)) {
    let publication = (&crate::astar::world_view::RegisteredWorld as &dyn GameWorld).inspect(|world| {
        let p = world.player_by_handle(player).map(PlayerView::from_player);
        crate::world::view::WorldPublication::for_player(p)
    });
    let token = publication.read();
    f(&mut Game { token: &token });
}

pub(super) fn tile<'t>(g: &mut impl SightScope<'t>, on: bool, tile: u64, player: u64) {
    let sight = if on { Sight::TileAdd } else { Sight::TileRemove };
    let token = g.read_token();
    Scope::tile(sight, player, tile, [-1, -1])
        .run(token, map_recording(token.view()).as_deref(), || tile_sight::tile_sight(g, on, tile, player));
}

pub(super) fn player_change<'t>(
    g: &mut impl SightScope<'t>,
    player: u64,
    tile: u64,
    at: [i32; 2],
    shared: bool,
    add: bool,
) {
    let sight = match (shared, add) {
        (true, true) => Sight::SharedAdd,
        (true, false) => Sight::SharedRemove,
        (false, true) => Sight::OwnAdd,
        (false, false) => Sight::OwnRemove,
    };
    let token = g.read_token();
    Scope::tile(sight, player, tile, if add { at } else { [-1, -1] }).run(
        token,
        map_recording(token.view()).as_deref(),
        || {
            let [x, y] = if add { at } else { [0, 0] };
            tile_sight::player_sight(g, add, shared, player, tile, x.into(), y.into());
        },
    );
}

pub fn player_sight_in(owner: &dyn GameWorld, player: u64, tile: u64, at: [i32; 2], shared: bool, add: bool) {
    with_player_in(owner, player, |g| player_change(g, player, tile, at, shared, add));
}

pub fn player_sight_for(owner: Option<&dyn GameWorld>, player: u64, tile: u64, at: [i32; 2], shared: bool, add: bool) {
    player_sight_in(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), player, tile, at, shared, add);
}

pub fn player_sight(player: u64, tile: u64, at: [i32; 2], shared: bool, add: bool) {
    player_sight_in(&crate::astar::world_view::RegisteredWorld, player, tile, at, shared, add);
}

/// A circle change and its capture share one set of arguments.
pub(super) fn circle<'t>(g: &mut impl SightScope<'t>, sight: Sight, player: u64, [x0, y0, x1, y1, radius]: [f32; 5]) {
    let token = g.read_token();
    Scope::circle(sight, player, [x0, y0, x1, y1, radius]).run(token, map_recording(token.view()).as_deref(), || {
        match sight {
            Sight::CircleAdd | Sight::CircleRemove => {
                tile_sight::circle(g, sight == Sight::CircleAdd, x0, y0, radius, player)
            }
            Sight::RingAdd | Sight::RingRemove => {
                tile_sight::ring_step(g, sight == Sight::RingAdd, x0, y0, x1, y1, radius, player)
            }
            Sight::CircleMove => tile_sight::move_circle(g, x0, y0, x1, y1, radius, player),
            _ => unreachable!("expected a sight circle operation"),
        }
    });
}

/// Clear the explored flags for every player on the save map.
pub fn prepare_save_in(owner: &dyn GameWorld, token: &WorldRead) {
    tile_sight::prepare_save(&mut OwnedGame { owner, token })
}

pub fn prepare_save_for(owner: Option<&dyn GameWorld>, token: &WorldRead) {
    prepare_save_in(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), token)
}

pub fn prepare_save(token: &WorldRead) {
    prepare_save_in(&crate::astar::world_view::RegisteredWorld, token)
}

pub fn fog_seen_in(owner: &dyn GameWorld, player: u64) {
    with_player_in(owner, player, |g| {
        let rec = map_recording(g.token.view());
        crate::app::sight_capture::whole(g.token, rec.as_deref(), Sight::FogSeen, player, || {
            tile_sight::fog_or_explore(g, true, player)
        })
    });
}

pub fn fog_seen_for(owner: Option<&dyn GameWorld>, player: u64) {
    fog_seen_in(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), player);
}

pub fn fog_seen(player: u64) {
    fog_seen_in(&crate::astar::world_view::RegisteredWorld, player);
}

pub fn explore_unseen_in(owner: &dyn GameWorld, player: u64) {
    with_player_in(owner, player, |g| {
        let rec = map_recording(g.token.view());
        crate::app::sight_capture::whole(g.token, rec.as_deref(), Sight::ExploreUnseen, player, || {
            tile_sight::fog_or_explore(g, false, player)
        })
    });
}

pub fn explore_unseen_for(owner: Option<&dyn GameWorld>, player: u64) {
    explore_unseen_in(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), player);
}

pub fn explore_unseen(player: u64) {
    explore_unseen_in(&crate::astar::world_view::RegisteredWorld, player);
}

/// Hold only handles across player changes. Each terrain borrow ends before the next
/// operation, as changing visibility can trigger other map updates.
struct Nearby<'a, 't> {
    game: &'a mut OwnedGame<'t>,
    source: crate::units::rec::MapSource,
    player: u64,
}

impl crate::app::map::SightMap for Nearby<'_, '_> {
    fn sight_enabled(&mut self) -> bool {
        crate::units::uu_cases::sight_updates_enabled_in(self.game.owner)
    }

    fn local_sees(&mut self, shared: bool) -> bool {
        let local = self.game.current_player();
        local == self.player
            || (shared
                && self.game.owner.inspect(|w| {
                    w.player_by_handle(local)
                        .zip(w.player_by_handle(self.player))
                        .is_some_and(|(a, b)| a.is_allied_with(b) && a.saved.mSharedLOS && b.saved.mSharedLOS)
                }))
    }

    fn tiles_near(&mut self, x: f32, y: f32, radius: f32, out: &mut Vec<[i32; 2]>) {
        #[cfg(not(test))]
        crate::units::uu_ffi::tiles_near_point_in(self.game.owner, [x, y, 0.0], radius, out);
        #[cfg(test)]
        crate::units::uu_tiles::tiles_near_point(x, y, radius, out);
    }

    fn valid_water_tile(&mut self, x: u32, y: u32) -> bool {
        self.game
            .owner
            .inspect(|w| self.source.select(w).map(|m| m.terrain.is_valid_tile(x, y) && m.terrain.is_water_tile(x, y)))
            .expect("sight terrain")
    }

    fn sight_at(&mut self, x: i32, y: i32, add: bool, shared: bool) {
        let tile = self.game.tile(x.into(), y.into());
        player_change(self.game, self.player, tile, [x, y], shared, add);
    }

    fn count_cell(&mut self, x: i32, y: i32, on: bool) {
        self.game.notify_minimap(x, y, on);
    }

    fn reference_tile(&mut self, x: u32, y: u32, on: bool) {
        self.game
            .owner
            .update(|w| {
                crate::units::rec::MapWrite::Plain(self.source).edit_in(w, |m| {
                    if on {
                        m.terrain.reference_tile(x, y);
                    } else {
                        m.terrain.dereference_tile(x, y);
                    }
                })
            })
            .expect("sight terrain");
    }
}

pub fn sight_near_in(owner: &dyn GameWorld, player: u64, [x, y]: [f32; 2], radius: f32, shared: bool, add: bool) {
    with_player_in(owner, player, |game| {
        let rec = map_recording(game.token.view());
        Scope::near(player, [x, y], radius, shared, add).run(game.token, rec.as_deref(), || {
            let map = game.token.view().and_then(|w| w.map()).map_or_else(
                || game.owner.inspect(|w| w.map().map_or(0, crate::world::Map::as_handle)),
                |m| m.handle(),
            );
            let mut near = Nearby { game, source: crate::units::rec::MapSource::Installed(map), player };
            crate::app::map::sight(&mut near, x, y, radius, shared, add);
        })
    });
}

pub fn sight_near_for(
    owner: Option<&dyn GameWorld>,
    player: u64,
    [x, y]: [f32; 2],
    radius: f32,
    shared: bool,
    add: bool,
) {
    sight_near_in(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), player, [x, y], radius, shared, add);
}

/// EEMap::AddSight and RemoveSight. Keep TSGT around the walk and MAPS after it.
pub fn sight_near(player: u64, [x, y]: [f32; 2], radius: f32, shared: bool, add: bool) {
    sight_near_in(&crate::astar::world_view::RegisteredWorld, player, [x, y], radius, shared, add);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ClassId, DoppelgangerId, PlayerId, TilePos, UnitId};
    use crate::units::dm_body::{has_doppelganger, DmHost, Records};
    use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    use crate::world::game_hooks::WorldAccess;
    use crate::world::{Map, Player, Unit, UnitClass};
    use std::panic::Location;
    use std::sync::Mutex;

    struct TestOwner(Mutex<WorldAccess>);

    impl GameWorld for TestOwner {
        fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            self.0.try_lock().expect("non-reentrant World read").read(caller, f);
        }
        fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            self.0.try_lock().expect("non-reentrant World write").write(caller, f);
        }
    }

    struct SightFixture {
        unit_id: UnitId,
        unit: u64,
        tile: u64,
        player: u64,
    }

    fn build_sight_world(hit_points: i32) -> (TestOwner, SightFixture) {
        let mut world = crate::World::new();

        let class_id = ClassId::new(1);
        let mut cls = UnitClass::new();
        cls.fields.mCategory = 2;
        cls.fields.mUnitType = 43;
        cls.fields.mTileSize = 1;
        cls.fields.mScale = 1.0;
        world.unit_classes_mut().insert(class_id, cls);

        let mut map = Box::new(Map::new(1.0));
        map.rts.mSize = 2;
        map.set_player_count(2);
        map.reserve_tiles(1);
        map.reset_grid(4);
        let (idx, tile) = map.take_next_tile(0.0).unwrap();
        map.set_grid_slot(0, 0, Some(idx));

        let mut sim_player = Box::new(Player::new());
        sim_player.rts.mPlayerID = 1;
        sim_player.rts.mSaveVisMap = true;
        let player = sim_player.as_handle();
        let player_id = PlayerId::new(1).unwrap();
        world.set_player(player_id, sim_player);

        let mut u = Box::new(Unit::new(true));
        u.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
        u.rts.mUnitID = 0x0100_0001;
        u.rts.mIsValid = true;
        u.rts.mPlayer = Some(player_id);
        u.rts.mTile = Some(TilePos::new(0, 0));
        u.rts.mTileX = 0;
        u.rts.mTileY = 0;
        u.unit.mHitPoints = hit_points;
        u.unit.mUnitClass = Some(class_id);
        u.complex.mIsBuilt = true;
        u.physical_model.scale = 1.0;
        let (unit_id, unit) = world.units_mut().insert(u, true);
        world.units_mut().get_mut(unit_id).unwrap().unit.mComplexUnit = Some(unit_id);
        map.tile_by_array_index_mut(idx as usize).unwrap().add_unit_raw(unit);
        world.install_map(map);

        (TestOwner(Mutex::new(WorldAccess::new(world))), SightFixture { unit_id, unit, tile, player })
    }

    #[test]
    fn sight_transitions_and_doppelgangers_isolate_across_two_independent_worlds() {
        let (owner_a, a) = build_sight_world(150);
        let (owner_b, b) = build_sight_world(275);
        assert_eq!(a.unit_id, b.unit_id);

        // Revealing tile (0, 0) for player 1 in world A raises sight and records first sighting only in world A.
        player_sight_in(&owner_a, a.player, a.tile, [0, 0], false, true);
        assert_eq!(dm_body::game::Game::for_owner(&owner_a).read(|w| w.visibility(a.tile, 1)), 2);
        assert_eq!(dm_body::game::Game::for_owner(&owner_b).read(|w| w.visibility(b.tile, 1)), 0);
        let explored_a = (&owner_a as &dyn GameWorld)
            .inspect(|w| w.player(PlayerId::new(1).unwrap()).unwrap().stats_store.last(0x18));
        let explored_b = (&owner_b as &dyn GameWorld)
            .inspect(|w| w.player(PlayerId::new(1).unwrap()).unwrap().stats_store.last(0x18));
        assert_eq!((explored_a, explored_b), (1, 0));

        // Dropping sight in world A transitions tile (0, 0) to explored (1) and leaves a doppelganger only in world A.
        player_sight_in(&owner_a, a.player, a.tile, [0, 0], false, false);
        assert_eq!(dm_body::game::Game::for_owner(&owner_a).read(|w| w.visibility(a.tile, 1)), 1);
        assert!(dm_body::game::Game::for_owner(&owner_a).read(|w| has_doppelganger(w, a.tile, a.unit)));
        assert!(!dm_body::game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, b.tile, b.unit)));

        // Exploring unseen tiles in world B transitions world B's tile to explored (1),
        // then showing and hiding it spawns world B's own doppelganger ID 1.
        explore_unseen_in(&owner_b, b.player);
        assert_eq!(dm_body::game::Game::for_owner(&owner_b).read(|w| w.visibility(b.tile, 1)), 1);
        player_sight_in(&owner_b, b.player, b.tile, [0, 0], false, true);
        assert_eq!(dm_body::game::Game::for_owner(&owner_b).read(|w| w.visibility(b.tile, 1)), 2);
        player_sight_in(&owner_b, b.player, b.tile, [0, 0], false, false);
        assert_eq!(dm_body::game::Game::for_owner(&owner_b).read(|w| w.visibility(b.tile, 1)), 1);
        let dop_a = dm_body::game::Game::for_owner(&owner_a).read(|w| w.slot(a.tile, 0).unwrap());
        let dop_b = dm_body::game::Game::for_owner(&owner_b).read(|w| w.slot(b.tile, 0).unwrap());
        assert_eq!(dop_a, dop_b);
        let dop_id = DoppelgangerId::from_raw(dop_a).unwrap();

        let hp_a =
            dm_body::game::Game::for_owner(&owner_a).read(|w| w.doppelganger(dop_id).unwrap().complex.mPackedHitPoints);
        let hp_b =
            dm_body::game::Game::for_owner(&owner_b).read(|w| w.doppelganger(dop_id).unwrap().complex.mPackedHitPoints);
        assert_eq!(hp_a & i32::MAX, 150);
        assert_eq!(hp_b & i32::MAX, 275);

        // Re-showing tile (0, 0) in world A clears world A's doppelganger while leaving world B's intact;
        // fog_seen_in then returns world A's visibility back to explored (1) without touching world B.
        player_sight_in(&owner_a, a.player, a.tile, [0, 0], false, true);
        assert_eq!(dm_body::game::Game::for_owner(&owner_a).read(|w| w.visibility(a.tile, 1)), 2);
        assert!(!dm_body::game::Game::for_owner(&owner_a).read(|w| has_doppelganger(w, a.tile, a.unit)));
        assert!(dm_body::game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, b.tile, b.unit)));
        fog_seen_in(&owner_a, a.player);
        assert_eq!(dm_body::game::Game::for_owner(&owner_a).read(|w| w.visibility(a.tile, 1)), 1);
        assert!(dm_body::game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, b.tile, b.unit)));
    }
}
