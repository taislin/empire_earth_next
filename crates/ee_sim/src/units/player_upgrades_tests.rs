//! The unit's stats set by `Init` over a local [`crate::World`]: the upgrade of the player `Init` was given.

use super::*;
use crate::ids::{ClassId, PlayerId};
use crate::units::eu_more::EE_UNITS_EUM_SET_STATS;
use crate::world::game_hooks::{with_world, with_world_mut};
use crate::world::player::Player;
use crate::world::unit::Unit;
use crate::world::unit_class::UnitClass;

/// The upgrades (fake addresses) at unit type 2 of the old world's player 1 and of the reload's.
const OLD_UPGRADE: u64 = 0x0a1d_0000;
const NEW_UPGRADE: u64 = 0x0e40_0000;

fn player(upgrade: u64) -> Box<Player> {
    let mut p = Box::new(Player::new());
    p.rts.mPlayerID = 1;
    p.objects.upgrades = vec![0, 0, upgrade];
    p
}

fn stats(unit: u64) -> u64 {
    with_world(|w| crate::ids::StatsHandle::opt_u64(crate::units::rec::unit_in(w, unit).unwrap().unit.mStats))
}

/// A reload (`ReloadSavedGame`) loads its game state while the old world is up: the loaded player 1 is staged but
/// the world's slot 1 is still the old world's player, freed by the clear that follows. A loaded unit's `Init`
/// (`mPlayer = player; mStats = mPlayer->mUnitClassUpgrades[type]`) must take the loaded player's upgrade, not the
/// upgrade of whatever player its id names (the scenario editor's Return to Editor read a freed upgrade's model).
#[test]
fn init_stats_are_the_given_players_while_a_reload_shares_the_id() {
    let id = PlayerId::new(1).unwrap();
    let class = ClassId::new(3);
    let loaded = player(NEW_UPGRADE);
    let (loaded_handle, unit) = with_world_mut(|w| {
        let mut c = UnitClass::new();
        c.fields.mUnitType = 2;
        w.unit_classes_mut().insert(class, c);
        w.set_player(id, player(OLD_UPGRADE));
        let loaded_handle = w.register_unplaced_player(loaded);
        w.stage_player(id, loaded_handle as usize); // occupied: the old player still answers the id
        let (uid, handle) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let u = w.units_mut().get_mut(uid).unwrap();
        u.rts.mPlayer = Some(id);
        u.unit.mUnitClass = Some(class);
        (loaded_handle, handle)
    });
    assert_eq!(with_world(|w| w.player_handle(id)), with_world(|w| w.player(id).unwrap().as_handle()));

    assert_eq!(eum(EE_UNITS_EUM_SET_STATS, unit, loaded_handle), Some(0));
    assert_eq!(stats(unit), NEW_UPGRADE);
    // without a player given: the unit's own player (the id's)
    assert_eq!(eum(EE_UNITS_EUM_SET_STATS, unit, 0), Some(0));
    assert_eq!(stats(unit), OLD_UPGRADE);
    with_world_mut(|w| {
        let _ = w.take_player_by_addr(loaded_handle as usize);
        w.clear();
    });
}
