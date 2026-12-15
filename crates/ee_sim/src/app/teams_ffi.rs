//! The teams' store (were `EEWorld::mTeams`, a `std::vector<EETeam>`; Rust owns them since round 12 and is their
//! only store since game core round 16), with stances read from its player slots.

use super::teams::{self, Teams};
use std::sync::Arc;

/// The team count (`mTeams.size()`).
pub fn count_in(world: &crate::World) -> usize {
    world.teams.len()
}

/// Team membership and the matching save counters at a single instant.
/// A subsequent diplomatic change copies the lists only if a reader still holds them.
pub struct TeamSnapshot {
    pub teams: Arc<Teams>,
    pub area_ids: crate::units::player_areas::AreaIds,
    /// Eligible teams in match order. Empty for membership-only reads.
    pub standings: Vec<Standing>,
}

impl TeamSnapshot {
    pub fn sole_team(&self) -> Option<&[u32]> {
        match self.teams.as_slice() {
            [team] => Some(team),
            _ => None,
        }
    }
}

/// Capture all countdown inputs under the same borrow as the team list.
/// Zero disables the wonder rule and skips all player and unit lookups.
pub fn snapshot_with_wonders(world: &crate::World, needed: u32) -> TeamSnapshot {
    TeamSnapshot {
        teams: Arc::clone(&world.teams),
        area_ids: world.area_ids,
        standings: standings_in(world, needed as usize),
    }
}

/// Player slots for this team, empty when absent.
pub fn players_in(world: &crate::World, team: usize) -> &[u32] {
    world.teams.get(team).map_or(&[], Vec::as_slice)
}

/// Current team membership and the first `needed` timestamps per player.
/// The winning entry is selected afterwards, without retaining unit handles.
pub struct Standing {
    /// Index in the matching TeamSnapshot, even when previous teams are ineligible.
    pub team_index: usize,
    pub wonders: Vec<(u32, u32)>,
}

fn wonders(world: &crate::World, slot: u32) -> &[u64] {
    use crate::units::player_lists::PlayerList;
    let lists = crate::ids::PlayerId::from_index(slot as usize)
        .and_then(|id| world.player(id))
        .and_then(|player| player.lists.as_deref());
    lists.map_or(&[][..], |l| l[PlayerList::Wonders].as_slice())
}

fn standings_in(world: &crate::World, needed: usize) -> Vec<Standing> {
    let mut standings = Vec::new();
    if needed == 0 {
        return standings;
    }
    for (team_index, players) in world.teams.iter().enumerate() {
        let mut entries = Vec::new();
        for &id in players {
            for &handle in wonders(world, id).iter().take(needed) {
                // The wonder's construction time occupies its cloak word.
                let time = crate::units::rec::unit_in(world, handle).map_or(0, |unit| unit.complex.mCloaked);
                entries.push((time, id));
            }
        }
        if entries.len() >= needed {
            standings.push(Standing { team_index, wonders: entries });
        }
    }
    standings
}

pub fn has_enough_wonders_in(w: &crate::World, team: usize) -> bool {
    let Some(view) = crate::world::WorldView::from_world(w) else { return false };
    let needed = view.wonders_to_win() as u32;
    needed != 0
        && players_in(w, team).iter().fold(0u32, |count, &id| count.wrapping_add(wonders(w, id).len() as u32)) >= needed
}

/// Borrow team membership in match order.
pub fn all_in(world: &crate::World) -> &Teams {
    &world.teams
}

/// A Lua call must never skip the destructor of an owned team list. Keep
/// the usual case on the stack and page longer overlapping lists in order.
#[derive(Clone, Copy)]
pub(crate) struct Allies {
    pub slots: [u8; 32],
    pub more: bool,
}

impl Allies {
    pub fn read(world: &crate::World, player: u32, present: &[bool; PLAYERS], skip: usize) -> Self {
        let mut members = all_in(world)
            .iter()
            .filter(|team| team.contains(&player))
            .flatten()
            .copied()
            .filter(|&id| id != player && id != 0 && present.get(id as usize) == Some(&true))
            .skip(skip);
        let slots = std::array::from_fn(|_| members.next().unwrap_or(0) as u8);
        Self { slots, more: members.next().is_some() }
    }
}

/// Test membership in a specific team.
pub fn contains_in(world: &crate::World, team: usize, player: u32) -> bool {
    world.teams.get(team).is_some_and(|p| p.contains(&player))
}

/// Snapshot only the player facts needed to regroup teams before changing them.
struct Stances {
    present: [bool; PLAYERS],
    observer: [bool; PLAYERS],
    enemy: [[bool; PLAYERS]; PLAYERS],
}

/// `mPlayers[17]`.
const PLAYERS: usize = 17;

impl Stances {
    /// Reads stances directly from `world`'s player slots (`0..17`).
    fn from_world(world: &crate::World) -> Self {
        let mut s =
            Stances { present: [false; PLAYERS], observer: [false; PLAYERS], enemy: [[false; PLAYERS]; PLAYERS] };
        for (pid, pl) in world.players() {
            let i = pid.index();
            if i >= PLAYERS {
                continue;
            }
            s.present[i] = true;
            s.observer[i] = pl.rts.mObserverMode;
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

/// `EEWorld::AddAlliance`.
pub fn ally_in(world: &mut crate::World, pair: (u32, u32)) {
    let s = Stances::from_world(world);
    teams::add_alliance(Arc::make_mut(&mut world.teams), pair.0, pair.1, &|x, y| s.enemy(x, y));
}

/// `EEWorld::BreakAlliance`.
pub fn break_alliance_in(world: &mut crate::World, pair: (u32, u32)) {
    let s = Stances::from_world(world);
    teams::break_alliance(Arc::make_mut(&mut world.teams), pair.0, pair.1, &|p| s.present(p), &|x, y| s.enemy(x, y));
}

/// `EEWorld::RemovePlayerFromTeams`.
pub fn remove_player_in(world: &mut crate::World, player: u32) {
    let s = Stances::from_world(world);
    teams::remove_player(Arc::make_mut(&mut world.teams), player, &|p| s.present(p), &|x, y| s.enemy(x, y));
}

/// Regroup the active players using their current stances.
pub fn rebuild_in(world: &mut crate::World, player_count: u32) {
    let s = Stances::from_world(world);
    world.teams =
        Arc::new(teams::rebuild(player_count, &|i| s.observer.get(i as usize).copied().unwrap_or(false), &|a, b| {
            s.enemy(a, b)
        }));
}

/// Preserve the order of loaded teams, including empty slots.
pub fn append_in(world: &mut crate::World, teams: Teams) {
    Arc::make_mut(&mut world.teams).extend(teams);
}

/// Clear the teams for a new game or world reset.
pub fn clear_in(world: &mut crate::World) {
    if let Some(teams) = Arc::get_mut(&mut world.teams) {
        teams.clear();
    } else {
        world.teams = Arc::default();
    }
}

/// Replace a team in the supplied world, allowing empty slots before it.
pub fn set_team_in(world: &mut crate::World, team: usize, players: &[u32]) {
    let teams = Arc::make_mut(&mut world.teams);
    if team >= teams.len() {
        teams.resize(team + 1, Vec::new());
    }
    teams[team] = players.to_vec();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_allies_follow_team_order_across_pages_and_skip_missing_slots() {
        let mut world = crate::World::new();
        let mut present = [false; PLAYERS];
        present[1..=3].fill(true);
        world.teams = Arc::new(vec![vec![2, 3], vec![1, 0, 4, 3, u32::MAX], vec![1, 2, 3, 2]]);
        Arc::make_mut(&mut world.teams).extend((0..29).map(|_| vec![2, 1]));
        let page = Allies::read(&world, 1, &present, 0);
        assert!(page.more);
        assert_eq!(&page.slots[..4], &[3, 2, 3, 2]);
        assert!(page.slots[4..].iter().all(|&x| x == 2));
        let next = Allies::read(&world, 1, &present, page.slots.len());
        assert!(!next.more);
        assert_eq!(&next.slots[..2], &[2, 0]);
    }

    #[test]
    fn team_snapshots_are_bound_to_the_supplied_world() {
        let mut first = crate::World::new();
        let mut second = crate::World::new();
        set_team_in(&mut first, 0, &[1, 3]);
        set_team_in(&mut second, 0, &[4]);
        first.area_ids.town = 11;
        second.area_ids.town = 22;
        let saved = snapshot_with_wonders(&first, 0);
        let other = snapshot_with_wonders(&second, 0);
        clear_in(&mut first);
        assert_eq!(saved.sole_team(), Some([1, 3].as_slice()));
        assert_eq!(saved.area_ids.town, 11);
        assert_eq!(other.sole_team(), Some([4].as_slice()));
        assert_eq!(other.area_ids.town, 22);
    }

    #[test]
    fn the_store_answers_count_players_and_membership() {
        let mut w = crate::World::new();
        append_in(&mut w, vec![vec![1, 3], vec![2]]);
        let saved = snapshot_with_wonders(&w, 0);
        assert_eq!(saved.teams.len(), 2);
        assert_eq!(saved.sole_team(), None);
        assert!(saved.standings.is_empty());
        assert!(contains_in(&w, 0, 3) && !contains_in(&w, 1, 3) && !contains_in(&w, 9, 1));
        clear_in(&mut w);
        assert!(all_in(&w).is_empty());
        assert_eq!(*saved.teams, vec![vec![1, 3], vec![2]]);
        append_in(&mut w, vec![vec![]]);
        assert_eq!(snapshot_with_wonders(&w, 0).sole_team(), Some([].as_slice()));
    }

    #[test]
    fn standing_bounds_each_players_wonders_and_uses_unsigned_times() {
        let mut world = crate::World::new();
        set_team_in(&mut world, 0, &[3, 2]);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.complex.mCloaked = u32::MAX;
        let (_, handle) = world.units_mut().insert(unit, false);
        use crate::units::player_lists::PlayerList;
        for (index, values) in [(3, vec![handle, 0]), (2, vec![0])] {
            let mut p = Box::new(crate::world::player::Player::new());
            p.lists.get_or_insert_with(Default::default)[PlayerList::Wonders] = values;
            world.set_player(crate::ids::PlayerId::new(index).unwrap(), p);
        }
        set_team_in(&mut world, 1, &[1]);
        set_team_in(&mut world, 2, &[2]);
        let teams = standings_in(&world, 1);
        assert_eq!(teams.len(), 2);
        assert_eq!(world.teams[teams[0].team_index], [3, 2]);
        assert_eq!(teams[0].wonders, [(u32::MAX, 3), (0, 2)]);
        assert_eq!(teams[1].team_index, 2);
        assert_eq!(world.teams[teams[1].team_index], [2]);
        assert_eq!(teams[1].wonders, [(0, 2)]);
        let two = standings_in(&world, 2);
        assert_eq!(two.len(), 1);
        assert_eq!(two[0].team_index, 0);
        assert_eq!(two[0].wonders, [(u32::MAX, 3), (0, 3), (0, 2)]);
        assert!(standings_in(&world, 0).is_empty());
        assert!(standings_in(&world, 4).is_empty());
    }

    #[test]
    fn setting_a_team_in_an_explicit_world_keeps_empty_slots() {
        let mut world = crate::World::default();
        set_team_in(&mut world, 2, &[3]);
        set_team_in(&mut world, 0, &[1, 2]);
        assert_eq!(all_in(&world), &[vec![1, 2], vec![], vec![3]]);
    }

    #[test]
    fn ordered_regrouping_uses_occupied_slots_and_skips_observers() {
        use crate::{ids::PlayerId, world::player::Player};

        let mut world = crate::World::default();
        for i in 1..=4 {
            let mut pl = Box::new(Player::new());
            pl.rts.mObserverMode = i == 4;
            for (j, e) in pl.saved.mEnemies.iter_mut().enumerate() {
                *e = u32::from((i == 3) != (j == 3));
            }
            world.set_player(PlayerId::from_index(i).unwrap(), pl);
        }
        rebuild_in(&mut world, 5);
        let expected = teams::rebuild(5, &|p| p == 4, &|a, b| (a == 3) != (b == 3));
        assert_eq!(*world.teams, expected);
        assert_eq!(*world.teams, [vec![3], vec![1, 2]]);
        let one = PlayerId::new(1).unwrap();
        world.player_mut(one).unwrap().saved.mEnemies[2] = 1;
        break_alliance_in(&mut world, (1, 2));
        assert_eq!(*world.teams, [vec![3], vec![2], vec![1]]);
        world.player_mut(one).unwrap().saved.mEnemies[2] = 0;
        ally_in(&mut world, (1, 2));
        assert_eq!(*world.teams, expected);
        remove_player_in(&mut world, 3);
        assert_eq!(*world.teams, [vec![1, 2]]);
        let stances = Stances::from_world(&world);
        assert!(!stances.present(0) && !stances.present(17) && !stances.present(400));
    }
}
