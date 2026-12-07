//! `EEWorld::CheckGameOver`'s world in the game (game_over.rs): the players and their units through the world views,
//! the rest through `ee_units_game_over_host` (EEWorld.cpp). Absent from a test binary.

#![cfg(not(test))]

use crate::units::game_over::{check_game_over, GameOverHost, RecoverUnit};
use crate::units::player_views::land_building;
use crate::world::{PlayerView, WorldRead, WorldView};

/// the rules' `mGameOptions.mDefeatWithoutRecovery`
pub const EE_UNITS_GAME_OVER_DEFEAT_RULE: i32 = 2;
/// team a's `GetVictoryState()` (the teams themselves: app teams_ffi.rs)
pub const EE_UNITS_GAME_OVER_TEAM_STATE: i32 = 4;
/// `mPlayers[a]->IsHuman()`
pub const EE_UNITS_GAME_OVER_IS_HUMAN: i32 = 7;
/// `RemovePlayerFromGame(b != 0, a)`
pub const EE_UNITS_GAME_OVER_REMOVE: i32 = 8;
/// `mPlayers[a]->SetGameResult(b)`
pub const EE_UNITS_GAME_OVER_SET_RESULT: i32 = 9;
/// player a can train a citizen: no citizen node, or `EEPlayer::CanAfford(node, citizen, 1)`
pub const EE_UNITS_GAME_OVER_CAN_TRAIN: i32 = 10;

struct Game<'t> {
    token: &'t WorldRead,
    world: WorldView<'t>,
}

impl<'t> Game<'t> {
    fn player(&self, i: u64) -> Option<PlayerView<'t>> {
        self.world.player(i as usize)
    }
    fn host(&mut self, op: i32, a: i64, b: i64) -> i64 {
        // SAFETY: the C++ switch over the world's live objects
        (crate::host::game().ee_units_game_over_host)(op, a, b)
    }
}

impl GameOverHost for Game<'_> {
    fn victory_enabled(&mut self) -> bool {
        self.world.victory_enabled()
    }
    fn num_players(&mut self) -> u64 {
        self.world.num_players()
    }
    fn scenario(&mut self) -> bool {
        crate::world::view::world_options(false).mIsScenarioGame
    }
    fn defeat_without_recovery(&mut self) -> bool {
        self.host(EE_UNITS_GAME_OVER_DEFEAT_RULE, 0, 0) != 0
    }
    fn teams(&mut self) -> usize {
        crate::app::teams_ffi::count()
    }
    fn team_state(&mut self, team: usize) -> i64 {
        self.host(EE_UNITS_GAME_OVER_TEAM_STATE, team as i64, 0)
    }
    fn team_players(&mut self, team: usize) -> Vec<u64> {
        crate::app::teams_ffi::players(team).into_iter().map(u64::from).collect()
    }
    fn exists(&mut self, player: u64) -> bool {
        self.player(player).is_some()
    }
    fn observer(&mut self, player: u64) -> bool {
        self.player(player).is_some_and(|p| p.observer())
    }
    fn end_of_game_count(&mut self, player: u64) -> i64 {
        self.player(player).map_or(0, |p| p.player().saved.mEndOfGameCount as i64)
    }
    fn game_result(&mut self, player: u64) -> u64 {
        self.player(player).map_or(0, |p| p.player().saved.mGameResult as u64)
    }
    fn is_human(&mut self, player: u64) -> bool {
        self.host(EE_UNITS_GAME_OVER_IS_HUMAN, player as i64, 0) != 0
    }
    fn remove(&mut self, won: bool, player: u64) {
        self.host(EE_UNITS_GAME_OVER_REMOVE, player as i64, won as i64);
    }
    fn set_result(&mut self, player: u64, result: i64) {
        self.host(EE_UNITS_GAME_OVER_SET_RESULT, player as i64, result);
    }
    fn can_train(&mut self, player: u64) -> bool {
        self.host(EE_UNITS_GAME_OVER_CAN_TRAIN, player as i64, 0) != 0
    }
    fn complex_units(&mut self, player: u64) -> Vec<u64> {
        // `GetNextComplexUnit`'s walk: each unit's complex unit, in list order
        self.player(player)
            .map_or_else(Vec::new, |p| p.units().map(|u| u.complex_unit_handle()).filter(|&x| x != 0).collect())
    }
    fn unit(&mut self, unit: u64) -> RecoverUnit {
        let Some(u) = crate::units::rec::unit_view(self.token, unit) else { return RecoverUnit::default() };
        let class = u.class();
        RecoverUnit {
            hit_points: u.hit_points(),
            first_part: u.previous_part_handle() == 0,
            vital: class.is_some_and(|c| c.vital()),
            naval_citizen: class.is_some_and(|c| c.category() == 0x16),
            land_building: class.is_some_and(|c| land_building(&c)),
            unit_type: class.map_or(0, |c| c.unit_type()),
            built: u.is_built(),
        }
    }
}

/// `EEWorld::CheckGameOver` of the world `world` (`&gWorld`)
pub fn ee_units_check_game_over(_world: u64) -> i64 {
    crate::units::goal_obj::with_world_read(|token| {
        let Some(w) = WorldView::global(token) else { return 0 };
        check_game_over(&mut Game { token, world: w })
    })
}
