//! The effects' plain reads of their unit through `ee_sim::world`'s views (the object plan's Lane R): what
//! `EEEffectHost.cpp`'s `Ask` answered with a field or two of the unit, its class, stats or owner. The 3D and 2D FFI
//! hosts (effect_rising.rs, effect_2d.rs) borrow `&World` via `with_world` and pass typed [`UnitView`] /
//! [`PlayerView`] handles here; every reader in this module is safe.

use ee_base::math::types::GeTransformation;
use ee_sim::world::{PlayerView, UnitView};
use ee_sim::World;

use crate::gfx::effect_farm::EeGfxFarmUnit;
use crate::gfx::effect_nuclear::EeGfxUnitTile;
use crate::gfx::effect_vent::EeGfxVentUnit;
use crate::gfx::effects::EeGfxColor;

const EE_GFX_FILL_ACTION_DEAD: u32 = 6003;
const EE_GFX_FILL_TYPE_MARKET_CP: u64 = 0x321;

fn the(unit: Option<UnitView<'_>>) -> UnitView<'_> {
    unit.expect("the effect's unit")
}

fn complex<'w>(world: &'w World, unit: Option<UnitView<'w>>) -> UnitView<'w> {
    the(unit).complex_unit_in(world).expect("the effect's unit's complex unit")
}

/// A cloaked complex unit of another player, the current player's enemy (`EEE3DCitizenBeam::Step`, the energy
/// wave's Queue: the unit's cloak only when it can cloak).
fn hidden(world: &World, c: UnitView<'_>, current: Option<PlayerView<'_>>) -> bool {
    let cloaked = if c.cloakable() { c.cloaked() } else { false };
    if !cloaked {
        return false;
    }
    let owner = c.player_in(world).expect("a unit's owner");
    let current = current.expect("a current player");
    owner.handle() != current.handle() && current.enemy(owner.id() as usize) != 0
}

/// `mUnit->mStats->GetScale()` (also the 2D `mStats->mScale`)
pub fn unit_scale(unit: Option<UnitView<'_>>) -> f32 {
    the(unit).stats().expect("a unit's stats").scale()
}

/// `mUnit->mComplexUnit->mPhysicalModel.GetLocation()`
pub fn unit_location(world: &World, unit: Option<UnitView<'_>>) -> GeTransformation {
    GeTransformation { m: complex(world, unit).transform_in(world) }
}

/// The citizen beam's unit (`dynamic_cast<EEComplexUnit*>(mUnit)`) is hidden.
pub fn beam_hidden(world: &World, unit: Option<UnitView<'_>>, player: Option<PlayerView<'_>>) -> bool {
    let u = the(unit);
    debug_assert!(u.is_complex(), "the beam's unit is a complex unit");
    hidden(world, u, player)
}

/// The energy wave's unit (`mUnit->mComplexUnit`) is hidden.
pub fn unit_hidden(world: &World, unit: Option<UnitView<'_>>, player: Option<PlayerView<'_>>) -> bool {
    hidden(world, complex(world, unit), player)
}

/// `mUnit->mComplexUnit->mPlayer->mColor`
pub fn player_color(world: &World, unit: Option<UnitView<'_>>) -> EeGfxColor {
    let c = complex(world, unit).player_in(world).expect("a unit's owner").color();
    EeGfxColor { red: c[0], green: c[1], blue: c[2] }
}

/// The nuclear explosion's place off the map: whether the unit is on it, its class's tile size, its tile.
pub fn unit_tile(world: &World, unit: Option<UnitView<'_>>) -> EeGfxUnitTile {
    let u = the(unit);
    let size = u.class_in(world).expect("a unit's class").unit_class().fields.mTileSize;
    let (x, y) = u.tile_xy();
    EeGfxUnitTile { on_map: u.has_tile_node(), size: size as f32, x: x as i32 as f32, y: y as i32 as f32 }
}

/// The damage vent's unit: dead (its complex unit's command), its stats' maximum hit points.
pub fn vent_unit(world: &World, unit: Option<UnitView<'_>>) -> EeGfxVentUnit {
    let max = the(unit).stats().expect("a unit's stats").max_hit_points() as i32;
    EeGfxVentUnit { dead: complex(world, unit).command_type() == EE_GFX_FILL_ACTION_DEAD, max_hit_points: max as f32 }
}

/// `mUnit->GetClass()->GetScale()`
pub fn unit_class_scale(world: &World, unit: Option<UnitView<'_>>) -> f32 {
    the(unit).class_in(world).expect("a unit's class").unit_class().fields.mScale
}

/// The icon is not shown over an unbuilt market: the unit is a complex unit of the market type, neither built nor a
/// foundation.
pub fn market_unbuilt(world: &World, unit: Option<UnitView<'_>>) -> bool {
    let Some(u) = unit.filter(|u| u.is_complex()) else { return false };
    let foundation = u.complex_fields().mIsFoundation;
    u.class_in(world).expect("a unit's class").unit_type() == EE_GFX_FILL_TYPE_MARKET_CP && !u.is_built() && !foundation
}

/// The farm's unit: its tile, its class's tile size, its complex unit's build state and crop variant (`mCloaked`).
pub fn farm_unit(world: &World, unit: Option<UnitView<'_>>) -> EeGfxFarmUnit {
    let unit = the(unit);
    let c = complex(world, Some(unit));
    let (x, y) = unit.tile_xy();
    let size = unit.class_in(world).expect("a unit's class").unit_class().fields.mTileSize;
    let variant = c.complex_fields().mCloaked;
    EeGfxFarmUnit { tile_x: x as i32, tile_y: y as i32, tile_size: size, built: c.is_built(), cloaked: variant as i32 }
}

/// `mUnit->mUnitClass->mSelectionSize`
pub fn selection_size(world: &World, unit: Option<UnitView<'_>>) -> f32 {
    the(unit).class_in(world).expect("a unit's class").unit_class().fields.mSelectionSize
}

/// An attack's target belongs to another player, not player 0, the current player's enemy.
pub fn confirm_enemy(world: &World, unit: Option<UnitView<'_>>, player: Option<PlayerView<'_>>) -> bool {
    let owner = the(unit).player_in(world).expect("a unit's owner");
    let current = player.expect("a current player");
    owner.handle() != current.handle() && current.enemy(owner.id() as usize) != 0 && owner.id() != 0
}

/// The effect has a unit with a complex unit.
pub fn has_complex(world: &World, unit: Option<UnitView<'_>>) -> bool {
    unit.is_some_and(|u| u.complex_unit_handle_in(world) != 0)
}

/// `mUnit->mStats->mMaxHitPoints`
pub fn max_hit_points(unit: Option<UnitView<'_>>) -> i32 {
    the(unit).stats().expect("a unit's stats").max_hit_points() as i32
}

/// The marching icons' owner: the complex unit's player is the current player and it is built.
pub fn icons_owner(world: &World, unit: Option<UnitView<'_>>, player: Option<PlayerView<'_>>) -> bool {
    let c = complex(world, unit);
    c.player_in(world).map(|o| o.handle()) == player.map(|p| p.handle()) && c.is_built()
}
