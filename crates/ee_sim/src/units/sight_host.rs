//! Sight transitions for complex units, using the shared tile and player visibility rules.

#![cfg(not(test))]

use crate::app::sight_capture::Sight;
use crate::units::sight::{sight, EeUnitsSightUnit, SightHost};
use crate::units::tile_sight_host as ts;
use crate::world::view::PlayerView;
use ts::Game;

/// `f` over the live player `player`'s view.
fn with_player<R: Default>(player: u64, f: impl FnOnce(&PlayerView<'_>) -> R) -> R {
    crate::units::uu_host::player_read(player, |p| f(&p))
}

fn unit_sight(t: &crate::world::RecordRead, u: u64) -> EeUnitsSightUnit {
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
            crate::units::cls_dispatch::is_land_building(cat as usize)
        }),
        tile_size: class.tile_size() as i32,
        wonder_bonus,
        node_kind: player
            .and_then(|p| p.tech_tree())
            .and_then(|tree| tree.node(class.technology()))
            .and_then(|node| node.data().map(|d| d.mKind))
            .unwrap_or(-1),
    }
}
impl SightHost for Game<'_> {
    fn updates_enabled(&mut self) -> bool {
        crate::units::uu_cases::sight_updates_enabled()
    }
    fn is_foundation(&mut self, u: u64) -> bool {
        crate::units::rec::with_unit(u, |u| {
            u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation
        })
        .unwrap_or(false)
    }
    fn center_offset(&mut self, u: u64, x: f32, y: f32) -> (f32, f32) {
        crate::units::cu_more::game::center_offset(u, x, y)
    }
    fn current_player(&mut self) -> u64 {
        self.token.view().map_or(0, |w| w.current_player().map_or(0, |p| p.handle()))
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
        let scope = if on { Sight::CircleAdd } else { Sight::CircleRemove };
        ts::circle(self, scope, player, [x, y, 0., 0., radius]);
    }
    fn tile(&mut self, x: i32, y: i32) -> u64 {
        // `gWorld.mMap->GetTile(x, y)`
        self.token
            .view()
            .map_or(0, |w| w.map().and_then(|m| m.tile(i64::from(x), i64::from(y))).map_or(0, |t| t.handle()))
    }
    fn tile_sight(&mut self, on: bool, tile: u64, player: u64) {
        // tile's `AddSight(player)` / `RemoveSight(player)` (kSightTileAdd, kSightTileRemove)
        ts::tile(self, on, tile, player);
    }
    fn shared_sight(&mut self, on: bool, player: u64, tile: u64, x: i32, y: i32) {
        ts::player_change(self, player, tile, [x, y], true, on);
    }
    fn show(&mut self, on: bool, x: i32, y: i32) {
        self.show_tile(x, y, on);
    }
    fn wonder_sight(&mut self, on: bool, player: u64, x: f32, y: f32) {
        use ee_data::world_constants::EEWorldConstant;
        let radius = ee_data::tables::ee_data_world_entry(EEWorldConstant::kWorldWonderSightRadius as u32).mFloatValue;
        ts::sight_near(player, [x, y], radius, false, on);
    }
    fn num_players(&mut self) -> u32 {
        self.token.view().map_or(0, |w| w.num_players() as u32)
    }
    fn player_at(&mut self, i: u32) -> u64 {
        self.token.view().map_or(0, |w| w.player(i as usize).map_or(0, |p| p.handle()))
    }
}

/// `EEComplexUnit::SightOn(x, y)` (`on` 1) and `SightOff(x, y)` (0) of unit `unit`.
pub fn ee_units_sight(unit: u64, x: u32, y: u32, on: u8) {
    let source = crate::world::RecordRead::scope(|t| unit_sight(t, unit));
    ts::with_player(source.player, |game| sight(source, game, unit, x, y, on != 0));
}
