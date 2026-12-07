//! The tile sight's world in the game (tile_sight.rs): the map, tiles and players read through the world views
//! (ee_sim::world), the visibility words written through each tile's `mVisibility`, and the C++ calls through
//! the sight host `ee_units_sight_host` (EEComplexUnit.cpp; units round 14: was `ee_units_tile_sight_host`). The entry
//! points the C++ forwarders and the sight bodies call, each inside its TSGT capture scope (ee_game sight_capture.rs;
//! units round 14: were EESightRings.cpp's helpers). Absent from a test binary.

#![cfg(not(test))]

use crate::units::sight_host::{
    EE_UNITS_SIGHT_SHOW, EE_UNITS_SIGHT_SHOW_OFF, EE_UNITS_SIGHT_SHOW_TILE, EE_UNITS_SIGHT_SHOW_TILE_OFF,
};
use crate::units::tile_sight::{self, SightWorld};
use crate::world::{MapView, WorldView};
use std::ffi::c_void;

/// `gDoppelgangerManager.TileShown(tile a, x c, y d, player b)`
pub const EE_UNITS_TILE_SIGHT_SHOWN: i32 = 14040;
/// `gDoppelgangerManager.TileHidden(tile a, player b)`
pub const EE_UNITS_TILE_SIGHT_HIDDEN: i32 = 14041;
/// player a's `mSavedGroups.Reset(0x18, 1)`
pub const EE_UNITS_TILE_SIGHT_FIRST: i32 = 14042;
// (the minimap's and the terrain mesh's counts are the sight host's EE_UNITS_SIGHT_SHOW* statements)

struct Game<'t> {
    world: Option<WorldView<'t>>,
    map: Option<MapView<'t>>,
}

impl<'t> Game<'t> {
    fn host(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) {
        // SAFETY: all sight ops are answered in Rust
        {
            let _ = crate::units::host_fwd::sight(op, a, b, c, d, &mut [0.0; 3]);
        }
    }
}

impl SightWorld for Game<'_> {
    fn tile(&mut self, x: i64, y: i64) -> u64 {
        self.map.and_then(|m| m.tile(x, y)).map_or(0, |t| t.handle())
    }
    fn map_size(&mut self) -> i64 {
        self.map.map_or(0, |m| m.size())
    }
    fn map_players(&mut self) -> u64 {
        self.map.map_or(0, |m| m.player_count())
    }
    fn word(&mut self, tile: u64, w: usize) -> u32 {
        crate::units::rec::with_tile(tile, |t| t.visibility_word(w)).flatten().unwrap_or(0)
    }
    fn set_word(&mut self, tile: u64, w: usize, value: u32) {
        crate::units::rec::with_tile_mut(tile, |t| t.set_visibility_word(w, value));
    }
    fn player_id(&mut self, player: u64) -> u32 {
        crate::units::rec::with_player(player, |p| p.id()).unwrap_or(0)
    }
    fn shared_los(&mut self, player: u64) -> bool {
        crate::units::rec::with_player(player, |p| p.shared_los()).unwrap_or(false)
    }
    fn enemy(&mut self, player: u64, id: u32) -> u64 {
        crate::units::rec::with_player(player, |p| p.enemy(id as usize)).unwrap_or(0)
    }
    fn allies(&mut self, player: u64) -> usize {
        crate::units::rec::with_player(player, |p| p.allies_len()).unwrap_or(0)
    }
    fn ally(&mut self, player: u64, i: usize) -> u64 {
        crate::units::rec::with_player(player, |p| p.ally_handle(i)).unwrap_or(0)
    }
    fn current_player(&mut self) -> u64 {
        self.world.and_then(|w| w.current_player()).map_or(0, |p| p.handle())
    }
    fn world_player(&mut self, i: usize) -> u64 {
        self.world.and_then(|w| w.player(i)).map_or(0, |p| p.handle())
    }
    fn tile_shown(&mut self, tile: u64, x: i64, y: i64, player: u64) {
        self.host(EE_UNITS_TILE_SIGHT_SHOWN, tile, player, x, y);
    }
    fn tile_hidden(&mut self, tile: u64, player: u64) {
        self.host(EE_UNITS_TILE_SIGHT_HIDDEN, tile, player, 0, 0);
    }
    fn first_sighting(&mut self, player: u64) {
        self.host(EE_UNITS_TILE_SIGHT_FIRST, player, 0, 0, 0);
    }
    fn show(&mut self, on: bool, x: i64, y: i64) {
        let (count, mesh) = if on {
            (EE_UNITS_SIGHT_SHOW, EE_UNITS_SIGHT_SHOW_TILE)
        } else {
            (EE_UNITS_SIGHT_SHOW_OFF, EE_UNITS_SIGHT_SHOW_TILE_OFF)
        };
        self.host(count, 0, 0, x, y);
        self.host(mesh, 0, 0, x, y);
    }
}

/// `map` 0: the world's (`gWorld.mMap`)
fn with_game(_world: u64, _map: u64, f: impl FnOnce(&mut Game<'_>)) {
    crate::units::rec::with_read(|token| {
        let w = WorldView::global(token);
        let m = w.and_then(|w| w.map());
        let mut game = Game { world: w, map: m };
        f(&mut game);
    });
}

/// `RTSTile::AddSight(player)` (`on` 1) / `RemoveSight(player)` of tile `tile`, in the TSGT scope `scope`
/// (`kSightTileAdd`, `kSightTileRemove`)
pub fn ee_units_tile_sight_tile(world: u64, scope: u32, on: u8, tile: u64, player: u64) {
    (crate::host::game().ee_app_sight_open_tile)(
        scope,
        player as usize as *const c_void,
        tile as usize as *const c_void,
        -1,
        -1,
        0,
    );
    with_game(world, 0, |g| tile_sight::tile_sight(g, on != 0, tile, player));
    (crate::host::game().ee_app_sight_close)();
}

/// EEPlayer's `AddSharedSight(tile, x, y)` (`on` 1, `shared` 1), `RemoveSharedSight(tile)` (0, 1), `AddOwnSight`
/// (1, 0), `RemoveOwnSight` (0, 0), in the TSGT scope `scope` (a removal names no coordinates: -1 to the capture, 0
/// to the body, as the original's calls)
#[allow(clippy::too_many_arguments)] // the C++ signatures'
pub fn ee_units_tile_sight_player(world: u64, scope: u32, on: u8, shared: u8, player: u64, tile: u64, x: i64, y: i64) {
    (crate::host::game().ee_app_sight_open_tile)(
        scope,
        player as usize as *const c_void,
        tile as usize as *const c_void,
        x as i32,
        y as i32,
        0,
    );
    let (x, y) = if on != 0 { (x, y) } else { (0, 0) };
    with_game(world, 0, |g| tile_sight::player_sight(g, on != 0, shared != 0, player, tile, x, y));
    (crate::host::game().ee_app_sight_close)();
}

/// EEPlayer's sight calls (ee/EESightCapture.h's scopes): `AddSharedSight(tile, x, y)`, `RemoveSharedSight(tile)`,
/// `AddOwnSight(tile, x, y)`, `RemoveOwnSight(tile)`
pub const EE_UNITS_SIGHT_PLAYER_ADD_SHARED: u32 = 4;
pub const EE_UNITS_SIGHT_PLAYER_REMOVE_SHARED: u32 = 5;
pub const EE_UNITS_SIGHT_PLAYER_ADD_OWN: u32 = 6;
pub const EE_UNITS_SIGHT_PLAYER_REMOVE_OWN: u32 = 7;

/// Player `player`'s sight call `scope` (one of the four above) at tile (`x`, `y`) of the world's map
/// (`gWorld.mMap->GetTileAtLocation`: none off the map); the removals name no coordinates (were EEPlayer's
/// `AddSharedSightAt`, `RemoveSharedSightAt`, `AddOwnSightAt`, `RemoveOwnSightAt`, EEComplexUnit.cpp).
pub fn player_sight_at(scope: u32, player: u64, x: i64, y: i64) {
    let Some((world, tile)) = crate::units::uu_host::read(|t| {
        let w = WorldView::global(t)?;
        Some((w.handle(), w.map().and_then(|m| m.tile(x, y)).map_or(0, |v| v.handle())))
    }) else {
        return;
    };
    let on = u8::from(scope == EE_UNITS_SIGHT_PLAYER_ADD_SHARED || scope == EE_UNITS_SIGHT_PLAYER_ADD_OWN);
    let shared = u8::from(scope == EE_UNITS_SIGHT_PLAYER_ADD_SHARED || scope == EE_UNITS_SIGHT_PLAYER_REMOVE_SHARED);
    let (x, y) = if on != 0 { (x, y) } else { (-1, -1) };
    ee_units_tile_sight_player(world, scope, on, shared, player, tile, x, y);
}

/// `EEAddSightCircle` (kind 0) / `EERemoveSightCircle` (1) of (x0, y0); `EEAddSightRingStep` (2),
/// `EERemoveSightRingStep` (3), `EEMoveSightCircle` (4) from (x0, y0) to (x1, y1); in the TSGT scope `scope`
#[allow(clippy::too_many_arguments)] // the C++ signatures'
pub fn ee_units_tile_sight_circle(
    world: u64,
    scope: u32,
    kind: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    player: u64,
) {
    (crate::host::game().ee_app_sight_open_circle)(scope, player as usize as *const c_void, x0, y0, x1, y1, radius, 0);
    with_game(world, 0, |g| match kind {
        0 | 1 => tile_sight::circle(g, kind == 0, x0, y0, radius, player),
        2 | 3 => tile_sight::ring_step(g, kind == 2, x0, y0, x1, y1, radius, player),
        _ => tile_sight::move_circle(g, x0, y0, x1, y1, radius, player),
    });
    (crate::host::game().ee_app_sight_close)();
}

/// `RTSMap::FogSeen(player)` (kind 0), `ExploreUnseen(player)` (1), `EEMap::PrepareSave`'s visibility pass (2)
/// of map `map`
pub fn ee_units_tile_sight_map(world: u64, map: u64, kind: u32, player: u64) {
    with_game(world, map, |g| match kind {
        0 | 1 => tile_sight::fog_or_explore(g, kind == 0, player),
        _ => tile_sight::prepare_save(g),
    });
}
