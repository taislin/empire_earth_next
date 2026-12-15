//! The scenario editor tab hosts' plain world reads (object storage lane S), answered over the world's views
//! (`ee_sim::world`) instead of their C++ cases in `Scenario Editor/EESERBUnitTypes.cpp` (`ee_screenscpp_sepl`) and
//! `EESEUnit.cpp` (`ee_screenscpp_seun`): the player count, a player's presence, computer player, enemy table and
//! id, and the unit class table's count and placement flags. The other ops (writes, the toolkit, the tech tree, the
//! computer player's flags, the editor's selection) stay the C++ host's.
//!
//! Threads (docs/progress/obj-lane-s.md "Threads"): these reads run on the UI thread under the world's write lock
//! (an action, the tab switch), under its read lock (`UpdateUI`), or on the editor's construction thread with none;
//! the token takes no lock, so it is right in all three.

use crate::screens::editor_players::*;
use crate::screens::editor_unit::*;

/// `kAIKindHero`, `kUnitCategoryLandMilitaryHero` (ee/EEUnitClassIDs.h).
const AI_KIND_HERO: u32 = 0x1b;
const CATEGORY_LAND_MILITARY_HERO: u32 = 0x17;
/// `kMovementAir`, `kMovementLand`, `kMovementSea`, `kMovementSpace`.
const MOVEMENT_AIR: u8 = 1;
const MOVEMENT_LAND: u8 = 2;
const MOVEMENT_SEA: u8 = 4;
const MOVEMENT_SPACE: u8 = 8;

/// The editor can be constructed without a live world. Never retain a manager
/// across a callback that may replace it.
#[cfg(not(test))]
pub(super) fn current_manager() -> Option<ee_sim::ids::ScenarioManagerId> {
    super::hud_views::dispatch(|screen| {
        ee_sim::ids::ScenarioManagerId::from_raw(screen.live?.fields().get().mScenarioManager as usize as u64)
    })
}

/// The editor asks about one enemy at a time. Borrow the table only for that op.
pub(crate) struct PlayerFacts<'a> {
    id: u32,
    computer: bool,
    enemies: &'a [u32; 17],
}

/// The world's reads an editor op needs.
pub(crate) trait EditorWorld {
    /// `gWorld.GetNumPlayers()`.
    fn num_players(&self) -> u64;
    /// `gWorld.mPlayers[i]`: (its `mPlayerID`, its computer player is set, `mEnemies`), None for an empty slot.
    fn player(&self, i: usize) -> Option<PlayerFacts<'_>>;
}

pub(super) fn class_at(world: &ee_sim::World, index: i32) -> Option<&ee_sim::world::UnitClass> {
    world.class(ee_sim::ids::ClassId::new(u16::try_from(index).ok()?))
}

/// Resolve the unit type and its editor filters from the same catalog slot.
pub(super) fn class_filters(world: &ee_sim::World, index: i32) -> Option<(i32, i32)> {
    let c = &class_at(world, index)?.fields;
    let mut flags = 0;
    let mut set = |on: bool, flag: i32| {
        if on {
            flags |= flag;
        }
    };
    set(c.mIsScenarioSelectable, EE_SCREENS_SEUN_CLASS_SELECTABLE);
    set(c.mIsGaiaPlaceable, EE_SCREENS_SEUN_CLASS_GAIA);
    set(c.mIsPlayerPlaceable, EE_SCREENS_SEUN_CLASS_PLAYER);
    set(c.mAIKind == AI_KIND_HERO || c.mCategory == CATEGORY_LAND_MILITARY_HERO, EE_SCREENS_SEUN_CLASS_HERO);
    set(c.mDomains & MOVEMENT_AIR != 0, EE_SCREENS_SEUN_CLASS_AIR);
    set(c.mIsLandBuildingClass, EE_SCREENS_SEUN_CLASS_BUILDING);
    set(c.mDomains & MOVEMENT_LAND != 0, EE_SCREENS_SEUN_CLASS_LAND);
    set(c.mDomains & MOVEMENT_SEA != 0, EE_SCREENS_SEUN_CLASS_SEA);
    set(c.mDomains & MOVEMENT_SPACE != 0, EE_SCREENS_SEUN_CLASS_SPACE);
    Some((c.mUnitType as i32, flags))
}

/// An op's answer from the world (`None`: the C++ host's op). `i` and `f` as the host's (in and out).
pub(crate) fn answer(w: &impl EditorWorld, op: u32, i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    let _ = f;
    let slot = |i: i32| usize::try_from(i).ok();
    Some(match op {
        EE_SCREENS_SEPL_OP_NUM_PLAYERS => w.num_players() as i32,
        EE_SCREENS_SEPL_OP_PLAYER_EXISTS => slot(i[0]).and_then(|p| w.player(p)).is_some() as i32,
        EE_SCREENS_SEPL_OP_IS_COMPUTER => slot(i[0]).and_then(|p| w.player(p)).is_some_and(|p| p.computer) as i32,
        EE_SCREENS_SEPL_OP_ENEMY => match (slot(i[0]).and_then(|p| w.player(p)), slot(i[1])) {
            (Some(p), Some(j)) if j < 17 => p.enemies[j] as i32,
            _ => 0,
        },
        EE_SCREENS_SEPL_OP_PLAYER_GET if i[1] == EE_SCREENS_SEPL_PV_ID => {
            slot(i[0]).and_then(|p| w.player(p)).map_or(0, |p| p.id as i32)
        }
        _ => return None,
    })
}

impl EditorWorld for super::hud_views::ScreenWorld<'_> {
    fn num_players(&self) -> u64 {
        self.live.map_or(0, |w| w.num_players())
    }
    fn player(&self, i: usize) -> Option<PlayerFacts<'_>> {
        let player = self.live?.player(i)?;
        Some(PlayerFacts {
            id: player.id(),
            computer: player.has_computer_player(),
            enemies: &player.player().saved.mEnemies,
        })
    }
}

/// An editor tab host op: traced (SGVW), answered here when it is a plain world read, else by `call` (C++).
#[cfg(not(test))]
pub(crate) fn host(
    op: u32,
    i: &mut [i32; 4],
    f: &mut [f32; 4],
    call: impl FnOnce(&mut [i32; 4], &mut [f32; 4]) -> i32,
) -> i32 {
    crate::screens::sgvw::editor(op, i, f, |i, f| {
        if !matches!(
            op,
            EE_SCREENS_SEPL_OP_NUM_PLAYERS
                | EE_SCREENS_SEPL_OP_PLAYER_EXISTS
                | EE_SCREENS_SEPL_OP_IS_COMPUTER
                | EE_SCREENS_SEPL_OP_ENEMY
                | EE_SCREENS_SEPL_OP_PLAYER_GET
        ) {
            return call(i, f);
        }
        let r = super::hud_views::dispatch(|screen| answer(screen, op, i, f));
        r.unwrap_or_else(|| call(i, f))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        players: Vec<Option<(u32, bool, [u32; 17])>>,
    }

    impl EditorWorld for Fake {
        fn num_players(&self) -> u64 {
            self.players.len() as u64
        }
        fn player(&self, i: usize) -> Option<PlayerFacts<'_>> {
            let (id, computer, enemies) = self.players.get(i)?.as_ref()?;
            Some(PlayerFacts { id: *id, computer: *computer, enemies })
        }
    }

    fn fake() -> Fake {
        let mut enemies = [0u32; 17];
        enemies[16] = u32::MAX;
        enemies[2] = 1;
        Fake { players: vec![Some((0, false, [0; 17])), None, Some((2, true, enemies))] }
    }

    fn ask(op: u32, i: [i32; 4]) -> (Option<i32>, [i32; 4]) {
        let mut i = i;
        let r = answer(&fake(), op, &mut i, &mut [0.0; 4]);
        (r, i)
    }

    #[test]
    fn players() {
        assert_eq!(ask(EE_SCREENS_SEPL_OP_NUM_PLAYERS, [0; 4]).0, Some(3));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_PLAYER_EXISTS, [2, 0, 0, 0]).0, Some(1));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_PLAYER_EXISTS, [1, 0, 0, 0]).0, Some(0));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_IS_COMPUTER, [2, 0, 0, 0]).0, Some(1));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_IS_COMPUTER, [0, 0, 0, 0]).0, Some(0));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_IS_COMPUTER, [1, 0, 0, 0]).0, Some(0));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_ENEMY, [2, 2, 0, 0]).0, Some(1));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_ENEMY, [2, 3, 0, 0]).0, Some(0));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_ENEMY, [1, 2, 0, 0]).0, Some(0));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_PLAYER_GET, [2, EE_SCREENS_SEPL_PV_ID, 0, 0]).0, Some(2));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_ENEMY, [2, 16, 0, 0]).0, Some(-1));
        assert_eq!(ask(EE_SCREENS_SEPL_OP_ENEMY, [2, 17, 0, 0]).0, Some(0));
        // the player's other values and every set are the C++ host's
        assert_eq!(ask(EE_SCREENS_SEPL_OP_PLAYER_GET, [2, EE_SCREENS_SEPL_PV_CAP, 0, 0]).0, None);
        assert_eq!(ask(EE_SCREENS_SEPL_OP_PLAYER_SET, [2, EE_SCREENS_SEPL_PV_ID, 0, 0]).0, None);
        assert_eq!(ask(EE_SCREENS_SEPL_OP_WORLD_GET, [0; 4]).0, None);
    }

    #[test]
    fn classes() {
        let mut world = ee_sim::World::new();
        let mut hero = ee_sim::world::UnitClass::new();
        hero.fields.mUnitType = 77;
        hero.fields.mAIKind = AI_KIND_HERO;
        hero.fields.mDomains = MOVEMENT_LAND;
        let mut ship = ee_sim::world::UnitClass::new();
        ship.fields.mUnitType = 5;
        ship.fields.mIsScenarioSelectable = true;
        ship.fields.mIsGaiaPlaceable = true;
        ship.fields.mIsPlayerPlaceable = true;
        ship.fields.mCategory = CATEGORY_LAND_MILITARY_HERO;
        ship.fields.mDomains = MOVEMENT_AIR | MOVEMENT_SEA | MOVEMENT_SPACE;
        ship.fields.mIsLandBuildingClass = true;
        world.unit_classes_mut().insert(ee_sim::ids::ClassId::new(0), hero);
        world.unit_classes_mut().insert(ee_sim::ids::ClassId::new(2), ship);
        assert_eq!(world.class_count(), 3);
        assert_eq!(class_filters(&world, 0), Some((77, EE_SCREENS_SEUN_CLASS_HERO | EE_SCREENS_SEUN_CLASS_LAND)));
        assert_eq!(class_filters(&world, 1), None);
        let all = EE_SCREENS_SEUN_CLASS_SELECTABLE
            | EE_SCREENS_SEUN_CLASS_GAIA
            | EE_SCREENS_SEUN_CLASS_PLAYER
            | EE_SCREENS_SEUN_CLASS_HERO
            | EE_SCREENS_SEUN_CLASS_AIR
            | EE_SCREENS_SEUN_CLASS_BUILDING
            | EE_SCREENS_SEUN_CLASS_SEA
            | EE_SCREENS_SEUN_CLASS_SPACE;
        assert_eq!(class_filters(&world, 2), Some((5, all)));
        assert_eq!(class_filters(&world, 3), None);
        assert_eq!(class_filters(&world, 65536), None);
        assert_eq!(answer(&fake(), EE_SCREENS_SEUN_OP_LIST_ADD, &mut [0; 4], &mut [0.; 4]), None);
    }
}
