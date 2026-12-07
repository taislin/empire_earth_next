//! The teams' store (were `EEWorld::mTeams`, a `std::vector<EETeam>`; Rust owns them since round 12 and is their
//! only store since game core round 16), the stances read through the world's callbacks.

use std::sync::Mutex;

use super::teams::{self, Teams};

static TEAMS: Mutex<Teams> = Mutex::new(Vec::new());

fn with_teams<R>(f: impl FnOnce(&mut Teams) -> R) -> R {
    f(&mut TEAMS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The team count (`mTeams.size()`).
pub fn count() -> usize {
    with_teams(|t| t.len())
}

/// Team `team`'s players (none past the end).
pub fn players(team: usize) -> Vec<u32> {
    with_teams(|t| t.get(team).cloned().unwrap_or_default())
}

/// The teams, copied.
pub fn all() -> Teams {
    with_teams(|t| t.clone())
}

/// `mTeams[team].ContainsPlayer(player)` (false past the end).
pub fn ee_app_teams_contains(team: usize, player: u32) -> bool {
    with_teams(|t| t.get(team).is_some_and(|p| p.contains(&player)))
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

/// `EEWorld::AddAlliance`.
pub fn ee_app_teams_ally(a: u32, b: u32, w: &EeAppTeamsWorld) {
    with_teams(|t| teams::add_alliance(t, a, b, &w.enemy));
}

/// `EEWorld::BreakAlliance`.
pub fn ee_app_teams_break(a: u32, b: u32, w: &EeAppTeamsWorld) {
    with_teams(|t| teams::break_alliance(t, a, b, &w.present, &w.enemy));
}

/// `EEWorld::RemovePlayerFromTeams`.
pub fn ee_app_teams_remove(player: u32, w: &EeAppTeamsWorld) {
    with_teams(|t| teams::remove_player(t, player, &w.present, &w.enemy));
}

/// `EEWorld::RebuildTeams`' teams over `count` players.
pub fn ee_app_teams_rebuild(count: u32, w: &EeAppTeamsWorld) {
    let rebuilt = teams::rebuild(count, &w.observer, &w.enemy);
    with_teams(|t| *t = rebuilt);
}

/// The teams emptied (a new game, a world cleared).
pub fn ee_app_teams_clear() {
    with_teams(|t| t.clear());
}

/// Team `team` (`team` = its count: a new team at the end) set to `players` (a load's teams, in order).
pub fn set_team(team: usize, players: &[u32]) {
    with_teams(|t| {
        if team >= t.len() {
            t.resize(team + 1, Vec::new());
        }
        t[team] = players.to_vec();
    });
}

/// The team count (`team` = -1 as usize) or team `team`'s players into `out` -> the length.
pub fn ee_app_teams_get(team: usize, out: &mut [u32]) -> usize {
    with_teams(|t| {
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
}
