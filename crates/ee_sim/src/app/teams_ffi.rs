//! The teams' store (were `EEWorld::mTeams`, a `std::vector<EETeam>`; Rust owns them since round 12 and is their
//! only store since game core round 16), the stances read through the world's callbacks.

use super::teams::{self, Teams};
use crate::world::game_hooks::{with_world, with_world_mut};

fn with_teams_read<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    with_world(f)
}

fn with_teams_mut<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    with_world_mut(f)
}

/// [`count`] operating directly on `world`.
pub fn count_in(world: &crate::World) -> usize {
    world.teams.len()
}

/// The team count (`mTeams.size()`).
pub fn count() -> usize {
    with_teams_read(count_in)
}

/// [`players`] operating directly on `world`.
pub fn players_in(world: &crate::World, team: usize) -> &[u32] {
    world.teams.get(team).map_or(&[], Vec::as_slice)
}

/// Team `team`'s players (none past the end).
pub fn players(team: usize) -> Vec<u32> {
    with_teams_read(|w| players_in(w, team).to_vec())
}

/// [`all`] operating directly on `world`.
pub fn all_in(world: &crate::World) -> &Teams {
    &world.teams
}

/// The teams, copied.
pub fn all() -> Teams {
    with_teams_read(|w| all_in(w).clone())
}

/// [`ee_app_teams_contains`] operating directly on `world`.
pub fn contains_in(world: &crate::World, team: usize, player: u32) -> bool {
    world.teams.get(team).is_some_and(|p| p.contains(&player))
}

/// `mTeams[team].ContainsPlayer(player)` (false past the end).
pub fn ee_app_teams_contains(team: usize, player: u32) -> bool {
    with_teams_read(|w| contains_in(w, team, player))
}

/// The world's players as the teams read them.
#[derive(Clone, Copy)]
pub struct EeAppTeamsWorld {
    /// `mPlayers[i] != NULL`
    pub present: fn(u32) -> bool,
    /// `mPlayers[i]->mObserverMode`
    pub observer: fn(u32) -> bool,
    /// `mPlayers[a]->mEnemies[b] != 0`
    pub enemy: fn(u32, u32) -> bool,
}

/// The players' stances, read through the world's callbacks before the teams are borrowed from the World: the
/// callbacks read the players, so they run outside the World borrow, and the teams are then changed in place (no
/// copy of the teams out of the World that a nested access would miss).
struct Stances {
    present: [bool; PLAYERS],
    enemy: [[bool; PLAYERS]; PLAYERS],
}

/// `mPlayers[17]`.
const PLAYERS: usize = 17;

impl Stances {
    /// The stances of the present players (an absent player has none: the callbacks would read nothing there).
    fn read(w: &EeAppTeamsWorld) -> Self {
        let mut s = Stances { present: [false; PLAYERS], enemy: [[false; PLAYERS]; PLAYERS] };
        for i in 0..PLAYERS as u32 {
            if !(w.present)(i) {
                continue;
            }
            s.present[i as usize] = true;
            for j in 0..PLAYERS as u32 {
                s.enemy[i as usize][j as usize] = (w.enemy)(i, j);
            }
        }
        s
    }

    /// Reads stances directly from `world`'s player slots (`0..17`).
    fn from_world(world: &crate::World) -> Self {
        let mut s = Stances { present: [false; PLAYERS], enemy: [[false; PLAYERS]; PLAYERS] };
        for (pid, pl) in world.players() {
            let i = pid.index();
            if i >= PLAYERS {
                continue;
            }
            s.present[i] = true;
            for j in 0..PLAYERS {
                s.enemy[i][j] = pl.saved.mEnemies.get(j).is_some_and(|&e| e != 0);
            }
        }
        s
    }

    fn present(&self, p: u32) -> bool {
        self.present.get(p as usize).copied().unwrap_or(false)
    }
    fn enemy(&self, a: u32, b: u32) -> bool {
        self.enemy.get(a as usize).and_then(|r| r.get(b as usize)).copied().unwrap_or(false)
    }
}

/// [`ee_app_teams_ally`] operating directly on `world` using its owned player stances.
pub fn ally_in(world: &mut crate::World, pair: (u32, u32)) {
    let s = Stances::from_world(world);
    teams::add_alliance(&mut world.teams, pair.0, pair.1, &|x, y| s.enemy(x, y));
}

/// `EEWorld::AddAlliance`.
pub fn ee_app_teams_ally(a: u32, b: u32, w: &EeAppTeamsWorld) {
    let s = Stances::read(w);
    with_teams_mut(|world| teams::add_alliance(&mut world.teams, a, b, &|x, y| s.enemy(x, y)));
}

/// [`ee_app_teams_break`] operating directly on `world` using its owned player stances.
pub fn break_alliance_in(world: &mut crate::World, pair: (u32, u32)) {
    let s = Stances::from_world(world);
    teams::break_alliance(&mut world.teams, pair.0, pair.1, &|p| s.present(p), &|x, y| s.enemy(x, y));
}

/// `EEWorld::BreakAlliance`.
pub fn ee_app_teams_break(a: u32, b: u32, w: &EeAppTeamsWorld) {
    let s = Stances::read(w);
    with_teams_mut(|world| {
        teams::break_alliance(&mut world.teams, a, b, &|p| s.present(p), &|x, y| s.enemy(x, y));
    });
}

/// [`ee_app_teams_remove`] operating directly on `world` using its owned player stances.
pub fn remove_player_in(world: &mut crate::World, player: u32) {
    let s = Stances::from_world(world);
    teams::remove_player(&mut world.teams, player, &|p| s.present(p), &|x, y| s.enemy(x, y));
}

/// `EEWorld::RemovePlayerFromTeams`.
pub fn ee_app_teams_remove(player: u32, w: &EeAppTeamsWorld) {
    let s = Stances::read(w);
    with_teams_mut(|world| teams::remove_player(&mut world.teams, player, &|p| s.present(p), &|x, y| s.enemy(x, y)));
}

/// [`ee_app_teams_rebuild`] operating directly on `world` using its owned player records.
pub fn rebuild_in(world: &mut crate::World, player_count: u32) {
    let mut observer = [false; PLAYERS];
    let s = Stances::from_world(world);
    for (pid, pl) in world.players() {
        let i = pid.index();
        if i < PLAYERS {
            observer[i] = pl.rts.mObserverMode;
        }
    }
    world.teams =
        teams::rebuild(player_count, &|i| observer.get(i as usize).copied().unwrap_or(false), &|a, b| s.enemy(a, b));
}

/// `EEWorld::RebuildTeams`' teams over `count` players.
pub fn ee_app_teams_rebuild(count: u32, w: &EeAppTeamsWorld) {
    let rebuilt = teams::rebuild(count, &w.observer, &w.enemy);
    with_teams_mut(|world| world.teams = rebuilt);
}

/// [`ee_app_teams_clear`] operating directly on `world`.
pub fn clear_in(world: &mut crate::World) {
    world.teams.clear();
}

/// The teams emptied (a new game, a world cleared).
pub fn ee_app_teams_clear() {
    with_teams_mut(clear_in);
}

/// [`set_team`] operating directly on `world`.
pub fn set_team_in(world: &mut crate::World, team: usize, players: &[u32]) {
    if team >= world.teams.len() {
        world.teams.resize(team + 1, Vec::new());
    }
    world.teams[team] = players.to_vec();
}

/// Team `team` (`team` = its count: a new team at the end) set to `players` (a load's teams, in order).
pub fn set_team(team: usize, players: &[u32]) {
    with_teams_mut(|w| set_team_in(w, team, players));
}

/// [`ee_app_teams_get`] operating directly on `world`.
pub fn get_in(world: &crate::World, team: usize, out: &mut [u32]) -> usize {
    if team == usize::MAX {
        return world.teams.len();
    }
    let Some(players) = world.teams.get(team) else { return 0 };
    for (dst, &p) in out.iter_mut().zip(players.iter()) {
        *dst = p;
    }
    players.len()
}

/// The team count (`team` = -1 as usize) or team `team`'s players into `out` -> the length.
pub fn ee_app_teams_get(team: usize, out: &mut [u32]) -> usize {
    with_teams_read(|w| get_in(w, team, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_answers_count_players_and_membership() {
        ee_app_teams_clear();
        set_team(0, &[1, 3]);
        set_team(1, &[2]);
        assert_eq!(count(), 2);
        assert_eq!(players(0), vec![1, 3]);
        assert!(players(5).is_empty());
        assert!(ee_app_teams_contains(0, 3) && !ee_app_teams_contains(1, 3) && !ee_app_teams_contains(9, 1));
        assert_eq!(all(), vec![vec![1, 3], vec![2]]);
        ee_app_teams_clear();
        assert_eq!(count(), 0);
    }

    /// The stance callbacks read the world (as the game's read its players) and run outside the teams' World borrow;
    /// the teams are changed in place.
    #[test]
    fn alliances_change_the_teams_in_place_with_the_stances_read_first() {
        fn present(p: u32) -> bool {
            // a World read, as a player lookup would make
            let _ = count();
            (1..=3).contains(&p)
        }
        fn observer(_: u32) -> bool {
            false
        }
        fn enemy(a: u32, b: u32) -> bool {
            let _ = count();
            (a == 3) != (b == 3)
        }
        let w = EeAppTeamsWorld { present, observer, enemy };
        ee_app_teams_clear();
        ee_app_teams_rebuild(4, &w);
        let together = |a: u32, b: u32| all().iter().any(|t| t.contains(&a) && t.contains(&b));
        assert!(together(1, 2) && !together(1, 3) && count() == 2);
        // still allied both ways: the break regroups them on one team
        ee_app_teams_break(1, 2, &w);
        assert!(together(1, 2) && !together(1, 3));
        ee_app_teams_ally(1, 2, &w);
        assert!(together(1, 2));
        ee_app_teams_remove(3, &w);
        assert!(!all().iter().any(|t| t.contains(&3)));
        ee_app_teams_clear();
    }
}
