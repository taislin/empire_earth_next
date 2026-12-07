//! `EEComplexUnit::SightOn`/`SightOff`'s host in the game (`ee_units_sight_host`, EEComplexUnit.cpp) and the entry
//! point (sight.rs). Absent from a test binary.

#![cfg(not(test))]

use crate::units::sight::{sight, EeUnitsSightUnit, SightHost};
use crate::units::tile_sight_host::{ee_units_tile_sight_circle, ee_units_tile_sight_player, ee_units_tile_sight_tile};
use crate::world::view::{PlayerView, WorldRead, WorldView};

/// unit `a`'s `GetTechTreeNode() != NULL ? GetTechTreeNode()->mData->mKind : -1`
pub const EE_UNITS_SIGHT_U_NODE_KIND: i32 = 4008;
/// `gSightUpdatesEnabled`
pub const EE_UNITS_SIGHT_ENABLED: i32 = 2;
/// unit `a`'s `AddCenterOffset(f[0], f[1])`
pub const EE_UNITS_SIGHT_CENTER: i32 = 4;
/// `gMiniMap->CountCellOn/Off(c, d)`, the terrain mesh's `ReferenceTile/DereferenceTile(c, d)`
pub const EE_UNITS_SIGHT_SHOW: i32 = 14;
/// `gWorld.mMap->AddSight/RemoveSight(player a, f[0], f[1], the wonder sight radius, false)`
pub const EE_UNITS_SIGHT_WONDER: i32 = 15;
/// the terrain mesh's `ReferenceTile(c, d)` (`EE_UNITS_SIGHT_SHOW` is the minimap's `CountCellOn`)
pub const EE_UNITS_SIGHT_SHOW_TILE: i32 = 23;
/// `gMiniMap->CountCellOff(c, d)`
pub const EE_UNITS_SIGHT_SHOW_OFF: i32 = 24;
/// the terrain mesh's `DereferenceTile(c, d)`
pub const EE_UNITS_SIGHT_SHOW_TILE_OFF: i32 = 25;
/// `gWorld.mMap->RemoveSight(player a, f[0], f[1], the wonder sight radius, false)` (`EE_UNITS_SIGHT_WONDER` the add)
pub const EE_UNITS_SIGHT_WONDER_OFF: i32 = 26;

struct Game;

// the TSGT scopes' kinds (ee/EESightCapture.h)
const SCOPE_TILE_ADD: u32 = 1;
const SCOPE_TILE_REMOVE: u32 = 2;
const SCOPE_PLAYER_ADD_SHARED: u32 = 4;
const SCOPE_PLAYER_REMOVE_SHARED: u32 = 5;
const SCOPE_CIRCLE_ADD: u32 = 10;
const SCOPE_CIRCLE_REMOVE: u32 = 11;

/// `&gWorld`
fn world() -> u64 {
    read_world_view(|w| w.handle())
}

fn with_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::units::uu_host::read(f)
}

/// `f` over the world's view (the sight's caller holds the world); its default without one.
fn read_world_view<R: Default>(f: impl FnOnce(&WorldView<'_>) -> R) -> R {
    with_read(|t| WorldView::global(t).map_or_else(R::default, |w| f(&w)))
}

/// `f` over the live player `player`'s view.
fn with_player<R: Default>(player: u64, f: impl FnOnce(&PlayerView<'_>) -> R) -> R {
    crate::units::uu_host::player_read(player, |p| f(&p))
}

impl Game {
    #[allow(clippy::too_many_arguments)] // the switch's operands
    fn op(&mut self, op: i32, _on: bool, a: u64, b: u64, c: i64, d: i64, f: &mut [f32; 3]) -> i64 {
        // SAFETY: the Rust host answers all remaining sight ops
        crate::units::host_fwd::sight(op, a, b, c, d, f).unwrap_or(0)
    }
    fn q(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
        self.op(op, false, a, b, c, d, &mut [0.0; 3])
    }
}

impl SightHost for Game {
    fn unit(&mut self, u: u64) -> EeUnitsSightUnit {
        // the records' members read here; the class's land building test and the tech node's kind are the host's
        let mut out = with_read(|t| {
            let view = crate::units::rec::unit_view(t, u).expect("ee_units::sight: a unit");
            let class = view.class().expect("ee_units::sight: the unit's class");
            let stats: f32 = view.stats().map_or(0.0, |s| s.upgrade().fields.mLineOfSight);
            let player = view.player();
            let hit_points: i32 = view.hit_points() as i32;
            let wonder_bonus: i32 = class.unit_class().fields.mWonderBonus;
            EeUnitsSightUnit {
                line_of_sight: stats + view.sight(),
                player: player.map_or(0, |p| p.handle()),
                save_vis_map: u8::from(player.is_some_and(|p| p.save_vis_map())),
                hit_points,
                is_built: u8::from(view.is_built()),
                land_building: u8::from({
                    let cat = class.category();
                    cat < 256
                        && matches!(
                            crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES
                                [crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING]
                                [cat as usize],
                            1 | 3
                        )
                }),
                tile_size: class.tile_size() as i32,
                wonder_bonus,
                node_kind: 0,
            }
        });
        out.node_kind = self.q(EE_UNITS_SIGHT_U_NODE_KIND, u, 0, 0, 0) as i32;
        out
    }
    fn updates_enabled(&mut self) -> bool {
        self.q(EE_UNITS_SIGHT_ENABLED, 0, 0, 0, 0) != 0
    }
    fn is_foundation(&mut self, u: u64) -> bool {
        crate::units::rec::with_unit(u, |u| {
            u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation
        })
        .unwrap_or(false)
    }
    fn center_offset(&mut self, u: u64, x: f32, y: f32) -> (f32, f32) {
        let mut f = [x, y, 0.0];
        self.op(EE_UNITS_SIGHT_CENTER, false, u, 0, 0, 0, &mut f);
        (f[0], f[1])
    }
    fn current_player(&mut self) -> u64 {
        read_world_view(|w| w.current_player().map_or(0, |p| p.handle()))
    }
    fn shared_los(&mut self, player: u64) -> bool {
        with_player(player, |p| p.shared_los())
    }
    fn allied(&mut self, a: u64, b: u64) -> bool {
        a == b
            || with_player(a, |pa| {
                with_player(b, |pb| pa.enemy(pb.id() as usize) == 0 && pb.enemy(pa.id() as usize) == 0)
            })
    }
    fn sharers(&mut self, player: u64) -> Vec<u64> {
        with_player(player, |p| (0..p.sight_sharers_len()).map(|i| p.sight_sharer_handle(i)).collect())
    }
    fn circle(&mut self, on: bool, x: f32, y: f32, radius: f32, player: u64) {
        // `EEAddSightCircle` / `EERemoveSightCircle` (kSightCircleAdd, kSightCircleRemove; units round 14: Rust's
        // entry, was the C++ forwarder)
        let (scope, kind) = if on { (SCOPE_CIRCLE_ADD, 0) } else { (SCOPE_CIRCLE_REMOVE, 1) };
        ee_units_tile_sight_circle(world(), scope, kind, x, y, 0.0, 0.0, radius, player);
    }
    fn tile(&mut self, x: i32, y: i32) -> u64 {
        // `gWorld.mMap->GetTile(x, y)`
        read_world_view(|w| w.map().and_then(|m| m.tile(i64::from(x), i64::from(y))).map_or(0, |t| t.handle()))
    }
    fn tile_sight(&mut self, on: bool, tile: u64, player: u64) {
        // tile's `AddSight(player)` / `RemoveSight(player)` (kSightTileAdd, kSightTileRemove)
        ee_units_tile_sight_tile(
            world(),
            if on { SCOPE_TILE_ADD } else { SCOPE_TILE_REMOVE },
            u8::from(on),
            tile,
            player,
        );
    }
    fn shared_sight(&mut self, on: bool, player: u64, tile: u64, x: i32, y: i32) {
        // player's `AddSharedSight(tile, x, y)` / `RemoveSharedSight(tile)` (kSightPlayerAddShared,
        // kSightPlayerRemoveShared; a removal names no coordinates)
        if on {
            ee_units_tile_sight_player(
                world(),
                SCOPE_PLAYER_ADD_SHARED,
                1,
                1,
                player,
                tile,
                i64::from(x),
                i64::from(y),
            );
        } else {
            ee_units_tile_sight_player(world(), SCOPE_PLAYER_REMOVE_SHARED, 0, 1, player, tile, -1, -1);
        }
    }
    fn show(&mut self, on: bool, x: i32, y: i32) {
        let (cell, mesh) = if on {
            (EE_UNITS_SIGHT_SHOW, EE_UNITS_SIGHT_SHOW_TILE)
        } else {
            (EE_UNITS_SIGHT_SHOW_OFF, EE_UNITS_SIGHT_SHOW_TILE_OFF)
        };
        self.op(cell, on, 0, 0, x as i64, y as i64, &mut [0.0; 3]);
        self.op(mesh, on, 0, 0, x as i64, y as i64, &mut [0.0; 3]);
    }
    fn wonder_sight(&mut self, on: bool, player: u64, x: f32, y: f32) {
        let op = if on { EE_UNITS_SIGHT_WONDER } else { EE_UNITS_SIGHT_WONDER_OFF };
        self.op(op, on, player, 0, 0, 0, &mut [x, y, 0.0]);
    }
    fn num_players(&mut self) -> u32 {
        read_world_view(|w| w.num_players() as u32)
    }
    fn player_at(&mut self, i: u32) -> u64 {
        read_world_view(|w| w.player(i as usize).map_or(0, |p| p.handle()))
    }
}

/// `EEComplexUnit::SightOn(x, y)` (`on` 1) and `SightOff(x, y)` (0) of unit `unit`.
pub fn ee_units_sight(unit: u64, x: u32, y: u32, on: u8) {
    sight(&mut Game, unit, x, y, on != 0)
}
