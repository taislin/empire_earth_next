//! Terrain levelling and runway construction.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 on LP64: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cls_host::ClsGame;
use crate::units::cls_level::{self as lv, LevelHost};
use crate::units::unit_class_fields::EeUnitsUnitClassFields;
use crate::units::uu::UuHost;
use crate::units::uu_host::Game;

fn with_owner<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    (&crate::astar::world_view::RegisteredWorld as &dyn crate::world::game_hooks::GameWorld).inspect(f)
}

impl LevelHost for ClsGame {
    type Camera = std::sync::Arc<crate::world::game_hooks::SharedWorld>;
    fn origin(&mut self, x: i64, y: i64) -> Option<(u64, Self::Camera)> {
        crate::units::rec::MapSource::Published
            .read(|world, map| {
                let tile = map.tile(i64::from(x as i32), i64::from(y as i32))?;
                Some((tile.as_handle(), world.shared.clone()))
            })
            .flatten()
    }
    fn map_tile(&mut self, x: i64, y: i64) -> u64 {
        let map = self.0.map();
        self.0.map_tile(map, x as i32, y as i32)
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        self.0.tile_height(tile)
    }
    fn set_tile_height(&mut self, tile: u64, height: f32) {
        if tile != 0 {
            crate::units::rec::with_tile_mut(tile, |t| t.set_height(height));
        }
    }
    fn mesh_z(&mut self, mesh: u64, x: i64, y: i64) -> f32 {
        crate::units::rec::MapSource::Installed(mesh)
            .read(|_, m| m.terrain.z(x as u32, y as u32))
            .expect("level terrain")
    }
    fn set_mesh_z(&mut self, mesh: u64, x: i64, y: i64, z: f32) {
        crate::units::rec::MapSource::Installed(mesh)
            .edit(|m| m.terrain.set_z(x as u32, y as u32, z))
            .expect("level terrain");
    }
    fn map_mesh(&mut self) -> u64 {
        self.0.map()
    }
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields {
        crate::units::host_fwd::class_fields_opt(class).unwrap_or_default()
    }
    fn land_building(&mut self, class: u64) -> bool {
        self.0.class(class).land_building != 0
    }
    fn class_of_type(&mut self, unit_type: u64) -> u64 {
        self.0.class_of_type(unit_type as i32).obj
    }
    fn unit_tile(&mut self, unit: u64) -> [i64; 2] {
        with_owner(|w| {
            crate::units::rec::unit_in(w, unit).map_or([0, 0], |u| [u.rts.mTileX as i64, u.rts.mTileY as i64])
        })
    }
    fn unit_facing(&mut self, unit: u64) -> (u64, Self::Camera) {
        super::player_units::UnitQuery::Unit(unit)
            .read(|world, unit| {
                let heading = world.units().get_by_handle(unit).map_or(0, |u| u.complex.mFacing as u64);
                (heading, world.shared.clone())
            })
            .expect("runway placement requires an installed simulation")
    }
    fn unit_class(&mut self, unit: u64) -> u64 {
        with_owner(|w| crate::units::rec::unit_class_handle_in(w, unit))
    }
    fn create_unit(&mut self, class: u64, x: i64, y: i64, player: i64, foundation: bool, creator: u64) -> u64 {
        let unit = crate::units::uck_dispatch::game::create_unit(
            class,
            creator,
            [x as i32, y as i32],
            player as i32,
            foundation,
        );
        with_owner(|w| crate::units::rec::complex_handle_in(w, unit as u64))
    }
    fn link_part(&mut self, unit: u64, other: u64) {
        crate::units::cu_misc::link_part(&mut crate::units::cu_body::game::Game::default(), unit, other);
    }
    fn set_facing(&mut self, unit: u64, facing: u64) {
        use crate::units::uc_body::{UcHost, UnitEdit};
        crate::units::uc_body::game::Game::default().edit_unit(unit, UnitEdit::Facing(facing as u32));
    }
    fn camera_following_off(&mut self, owner: Self::Camera) {
        owner.camera.set_following(false);
    }
}

fn game() -> ClsGame {
    ClsGame(Game)
}

/// `EEUnitClass::LevelGround(mesh, x, y, z)`.
pub fn ee_units_lv_level_ground(class: u64, mesh: u64, x: u64, y: u64, z: &mut f32) {
    lv::level_ground(&mut game(), class, mesh, x, y, z);
}

/// `EEUnitClass::CreateRunways(airport, player, foundation)`.
pub fn ee_units_lv_create_runways(class: u64, unit: u64, player: i64, foundation: u8) {
    lv::create_runways(&mut game(), class, unit, player, foundation != 0);
}
