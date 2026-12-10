//! The teams' store (were `EEWorld::mTeams`, a `std::vector<EETeam>`; Rust owns them since round 12 and is their
//! only store since game core round 16), the stances read through the world's callbacks.

use super::teams::{self, Teams};
use crate::world::game_hooks::{with_world, with_world_mut};

fn with_teams_read<R>(f: impl FnOnce(&Teams) -> R) -> R {
    with_world(|w| f(&w.teams))
}

fn with_teams_mut<R>(f: impl FnOnce(&mut Teams) -> R) -> R {
    with_world_mut(|w| f(&mut w.teams))
}

/// The team count (`mTeams.size()`).
pub fn count() -> usize {
    with_teams_read(|t| t.len())
}

/// Team `team`'s players (none past the end).
pub fn players(team: usize) -> Vec<u32> {
    with_teams_read(|t| t.get(team).cloned().unwrap_or_default())
}

/// The teams, copied.
pub fn all() -> Teams {
    with_teams_read(|t| t.clone())
}

/// `mTeams[team].ContainsPlayer(player)` (false past the end).
pub fn ee_app_teams_contains(team: usize, player: u32) -> bool {
    with_teams_read(|t| t.get(team).is_some_and(|p| p.contains(&player)))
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
    fn present(&self, p: u32) -> bool {
        self.present.get(p as usize).copied().unwrap_or(false)
    }
    fn enemy(&self, a: u32, b: u32) -> bool {
        self.enemy.get(a as usize).and_then(|r| r.get(b as usize)).copied().unwrap_or(false)
    }
}

/// `EEWorld::AddAlliance`.
pub fn ee_app_teams_ally(a: u32, b: u32, w: &EeAppTeamsWorld) {
    let s = Stances::read(w);
    with_teams_mut(|t| teams::add_alliance(t, a, b, &|x, y| s.enemy(x, y)));
}

/// `EEWorld::BreakAlliance`.
pub fn ee_app_teams_break(a: u32, b: u32, w: &EeAppTeamsWorld) {
    let s = Stances::read(w);
    with_teams_mut(|t| teams::break_alliance(t, a, b, &|p| s.present(p), &|x, y| s.enemy(x, y)));
}

/// `EEWorld::RemovePlayerFromTeams`.
pub fn ee_app_teams_remove(player: u32, w: &EeAppTeamsWorld) {
    let s = Stances::read(w);
    with_teams_mut(|t| teams::remove_player(t, player, &|p| s.present(p), &|x, y| s.enemy(x, y)));
}

/// `EEWorld::RebuildTeams`' teams over `count` players.
pub fn ee_app_teams_rebuild(count: u32, w: &EeAppTeamsWorld) {
    let rebuilt = teams::rebuild(count, &w.observer, &w.enemy);
    with_teams_mut(|t| *t = rebuilt);
}

/// The teams emptied (a new game, a world cleared).
pub fn ee_app_teams_clear() {
    with_teams_mut(|t| t.clear());
}

/// Team `team` (`team` = its count: a new team at the end) set to `players` (a load's teams, in order).
pub fn set_team(team: usize, players: &[u32]) {
    with_teams_mut(|t| {
        if team >= t.len() {
            t.resize(team + 1, Vec::new());
        }
        t[team] = players.to_vec();
    });
}

/// The team count (`team` = -1 as usize) or team `team`'s players into `out` -> the length.
pub fn ee_app_teams_get(team: usize, out: &mut [u32]) -> usize {
    with_teams_read(|t| {
        if team == usize::MAX {
            return t.len();
        }
        let Some(players) = t.get(team) else { return 0 };
        for (dst, &p) in out.iter_mut().zip(players.iter()) {
            *dst = p;
        }
        players.len()
    })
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
