use super::*;
use crate::units::player::EeUnitsPlayerFields;
use crate::units::player_save::EeUnitsPlayerSaved;
use crate::units::player_stats::EeUnitsPlayerStats;

/// Two players: this one (id 1) and the other (address 7, id 2) with its stance toward this one; every call but the
/// reads is logged.
struct World {
    saved: std::rc::Rc<std::cell::RefCell<EeUnitsPlayerSaved>>,
    other_stance: u32,
    save_vis: bool,
    viewed_other: bool,
    current: u64,
    log: Vec<String>,
}

fn redraw(world: &mut World) {
    world.log.push("redraw".into());
}

impl PlayerHost for World {
    fn share_bonus(&mut self, remove: bool) {
        self.log.push(format!("share {remove}"));
    }
    fn diplomacy(&mut self) -> &mut dyn Diplomacy {
        self
    }
    fn request_sharing(&mut self, other: u64, add: bool) {
        self.log.push(format!("request {other} {add}"));
    }
}

impl Diplomacy for World {
    fn reconcile(&self, other: u64, change: TeamChange) -> bool {
        self.view(other, change.toward()).stance == 0
    }
    fn view(&self, p: u64, _: usize) -> View {
        let other = p == 7;
        View {
            id: if other { 2 } else { 1 },
            save_vis: self.save_vis,
            stance: if other { self.other_stance } else { 0 },
        }
    }
    fn sight(&mut self, p: u64, on: bool, land: bool) {
        self.log.push(format!("sight {p} {on} {land}"));
    }
    fn ally(&mut self, p: u64, other: u64, add: bool) {
        self.log.push(format!("ally {p} {other} {add}"));
    }
    fn events(&mut self, p: u64, show: bool) {
        self.log.push(format!("events {p} {show}"));
    }
    fn refresh_local(&mut self, other: u64) {
        if other == self.current || self.current == 0 {
            self.log.push("visibility".into());
        }
    }
    fn viewing(&self, _: u64) -> bool {
        self.viewed_other
    }
    fn clear_view(&mut self) {
        self.log.push("clear selection".into());
    }
    fn reset_wonders(&mut self, other: u64) {
        self.log.push(format!("timers {other}"));
    }
    fn store_stance(&mut self, target: usize, stance: u32) {
        if let Some(slot) = self.saved.borrow_mut().mEnemies.get_mut(target) {
            *slot = stance;
        }
        self.log.push("store".into());
    }
    fn set_sharer(&mut self, other: u64, add: bool) {
        self.log.push(format!("sharers {other} {add}"));
    }
}

#[test]
fn sight_links_are_rechecked_after_each_callback() {
    let flipped = std::cell::Cell::new(false);
    let mut applied = Vec::new();
    walk_sight(
        |previous| match previous {
            0 => Some((10, false)),
            10 => Some((20, true)),
            20 if !flipped.get() => Some((30, true)),
            _ => None,
        },
        |u| {
            applied.push(u);
            flipped.set(true);
        },
    );
    assert_eq!(applied, [20]);
}

struct Records {
    saved: Box<EeUnitsPlayerSaved>,
    fields: Box<EeUnitsPlayerFields>,
    stats: EeUnitsPlayerStats,
}

impl Records {
    fn new() -> Self {
        let mut r = Records { saved: Box::default(), fields: Box::default(), stats: EeUnitsPlayerStats::default() };
        r.saved.mEnemies = [1; 17];
        r
    }
    fn run(&mut self, w: &mut World, body: impl FnOnce(&mut Player<World>)) {
        let saved = std::rc::Rc::new(std::cell::RefCell::new(std::mem::take(&mut *self.saved)));
        let fields = std::rc::Rc::new(std::cell::RefCell::new(std::mem::take(&mut *self.fields)));
        w.saved = saved.clone();
        let mut p = Player {
            h: w,
            backing: crate::units::player::PlayerBacking::Test {
                saved: std::rc::Rc::clone(&saved),
                fields: std::rc::Rc::clone(&fields),
                stats: Some(&self.stats),
            },
        };
        body(&mut p);
        *self.saved = saved.take();
        *self.fields = fields.take();
    }
}

fn world(other_stance: u32) -> World {
    World { saved: Default::default(), other_stance, save_vis: true, viewed_other: false, current: 0, log: Vec::new() }
}

#[test]
fn a_mutual_alliance_moves_both_players_sight_and_lists_the_allies() {
    let mut w = world(0);
    let mut r = Records::new();
    r.fields.mWonderState.powers = vec![5, 3, 5];
    r.run(&mut w, |p| p.set_diplomatic_stance(7, 0, true, redraw));
    assert_eq!(r.saved.mEnemies[2], 0);
    assert_eq!(
        w.log,
        [
            "request 7 false", // the enemy sight power, once per holding
            "request 7 false",
            "timers 7", // the wonder timers
            "sight 0 false false",
            "events 0 false",
            "sight 7 false false",
            "events 7 false",
            "ally 0 7 true",
            "ally 7 0 true",
            "store", // the store's table at the alliance
            "sight 0 true false",
            "events 0 true",
            "sight 7 true false",
            "events 7 true",
            "visibility", // this player is the local one: its terrain
            "store",
            "share true",
            "share false",
            "redraw",
        ]
    );
}

#[test]
fn a_one_sided_alliance_only_changes_the_stance() {
    let mut w = world(1);
    w.current = 99;
    let mut r = Records::new();
    r.run(&mut w, |p| p.set_diplomatic_stance(7, 0, true, redraw));
    assert_eq!(r.saved.mEnemies[2], 0);
    assert_eq!(w.log, ["store", "share true", "share false", "redraw"]);
    // without a map the ally is listed at once
    let mut w = world(1);
    w.current = 99;
    let mut r = Records::new();
    r.run(&mut w, |p| p.set_diplomatic_stance(7, 0, false, redraw));
    assert_eq!(w.log[0], "ally 0 7 true");
    // the same stance: nothing
    let mut w = world(1);
    r.run(&mut w, |p| p.set_diplomatic_stance(7, 0, false, redraw));
    assert!(w.log.is_empty());
}

#[test]
fn breaking_a_mutual_alliance_drops_the_allies_and_the_viewed_unit() {
    let mut w = world(0);
    w.viewed_other = true;
    w.current = 7;
    let mut r = Records::new();
    r.saved.mEnemies[2] = 0;
    r.fields.mWonderState.powers = vec![5];
    r.run(&mut w, |p| p.set_diplomatic_stance(7, 2, true, redraw));
    assert_eq!(r.saved.mEnemies[2], 2);
    assert_eq!(
        w.log,
        [
            "request 7 true",
            "sight 0 false false",
            "sight 7 false false",
            "ally 0 7 false",
            "ally 7 0 false",
            "store",
            "sight 0 true false",
            "sight 7 true false",
            "clear selection",
            "visibility", // the other player is the local one
            "store",
            "share true",
            "share false",
            "redraw",
        ]
    );
}

#[test]
fn without_the_saved_visibility_only_the_stance_changes() {
    let mut w = world(0);
    w.save_vis = false;
    w.current = 99;
    let mut r = Records::new();
    r.run(&mut w, |p| p.set_diplomatic_stance(7, 0, true, redraw));
    assert_eq!(w.log, ["store", "share true", "share false", "redraw"]);
}

#[test]
fn sight_sharers_and_the_shared_line_of_sight() {
    let mut w = world(0);
    let mut r = Records::new();
    r.run(&mut w, |p| {
        p.sight_sharer(7, true);
        p.sight_sharer(7, false);
    });
    assert_eq!(
        w.log,
        [
            "sight 0 false true",
            "sharers 7 true",
            "sight 0 true true",
            "sight 0 false true",
            "sharers 7 false",
            "sight 0 true true"
        ]
    );
    w.log.clear();
    r.saved.mSharedLOS = true;
    r.run(&mut w, |p| {
        p.set_shared_los(true);
        p.set_shared_los(false);
    });
    assert!(!r.saved.mSharedLOS);
    assert_eq!(w.log, ["sight 0 false false", "events 0 false", "sight 0 true false", "events 0 true"]);
}

#[test]
fn team_change_rechecks_the_reciprocal_stance_after_redraw() {
    let mut w = world(1);
    let mut r = Records::new();
    r.run(&mut w, |p| {
        let change = p.change_stance([1, 2], 7, 0, true, |w| {
            assert_eq!(w.log.last().unwrap(), "share false");
            w.other_stance = 0;
        });
        assert!(matches!(change, Some(TeamChange::Ally(1, 2))));
        assert!(p.change_stance([1, 2], 7, 0, true, |_| panic!("unchanged stance must not redraw")).is_none());
    });
}

#[test]
fn only_mutual_stance_transitions_change_teams() {
    let mut w = world(1);
    let mut r = Records::new();
    r.run(&mut w, |p| {
        assert!(p.change_stance([1, 2], 7, 0, true, redraw).is_none());
        assert!(p.change_stance([1, 2], 7, 1, true, redraw).is_none());
    });
    w.other_stance = 0;
    r.run(&mut w, |p| {
        assert!(matches!(p.change_stance([1, 2], 7, 0, true, redraw), Some(TeamChange::Ally(1, 2))));
        assert!(p.change_stance([1, 2], 7, 0, true, redraw).is_none());
        assert!(matches!(p.change_stance([1, 2], 7, 1, true, redraw), Some(TeamChange::Break(1, 2))));
        assert!(p.change_stance([1, 2], 7, 2, true, redraw).is_none());
    });
}

#[test]
fn load_uses_each_staged_players_own_sight_setting_and_archive_order() {
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    let mut w = crate::World::new();
    let mut add = |id, shares| {
        let mut p = Box::new(crate::world::Player::new());
        p.rts.mPlayerID = id;
        p.saved.mSharedLOS = shares;
        p.lists = Some(Box::<EeUnitsPlayerLists>::default());
        w.register_unplaced_player(p)
    };
    let (a, b, c) = (add(1, true), add(2, false), add(3, true));
    let mut old = Box::new(crate::world::Player::new());
    old.rts.mPlayerID = 1;
    old.saved.mEnemies[2] = 1;
    w.set_player(crate::ids::PlayerId::new(1).unwrap(), old);
    w.player_by_handle_mut(c).unwrap().saved.mEnemies[2] = 1;
    super::RestoreSight(&[c as usize, a as usize, b as usize]).restore(&mut w);
    let allies = |p| &w.player_by_handle(p).unwrap().lists.as_deref().unwrap()[PlayerList::Allies];
    assert_eq!(allies(a), &[c, b]);
    assert!(allies(b).is_empty());
    assert_eq!(allies(c), &[a]);
}

#[test]
fn reconciliation_and_departure_use_the_borrowed_roster_and_leave_other_seats_live() {
    use crate::app::teams_ffi::all_in;
    let mut w = crate::World::new();
    let first = Box::new(crate::world::Player::new());
    let mut second = Box::new(crate::world::Player::new());
    let (a, b) = (first.as_handle(), second.as_handle());
    second.saved.mEnemies[1] = 1;
    w.set_player(crate::ids::PlayerId::from_index(1).unwrap(), first);
    w.set_player(crate::ids::PlayerId::from_index(2).unwrap(), second);
    let join = || Reconcile { other: b, change: TeamChange::Ally(1, 2) };
    assert!(!join().apply_in(&mut w));
    assert!(all_in(&w).is_empty());
    w.player_by_handle_mut(b).unwrap().saved.mEnemies[1] = 0;
    assert!(join().apply_in(&mut w));
    assert_eq!(all_in(&w), &[vec![1, 2]]);
    LeaveTeam { player: a, slot: 1, reason: Departure::Finished { reveal: true, time: 93 } }.apply_in(&mut w);
    assert_eq!(all_in(&w), &[vec![2]]);
    let former = w.player_by_handle(a).unwrap();
    assert!(former.rts.mSeesAll);
    assert_eq!(former.statistics.mEndTime, 93);
    assert!(!former.saved.mDisconnected);
    LeaveTeam { player: b, slot: 2, reason: Departure::Disconnected }.apply_in(&mut w);
    assert!(w.player_by_handle(b).unwrap().saved.mDisconnected);
    // Removing the final player keeps an empty team in the retail list.
    assert_eq!(all_in(&w), &[Vec::<u32>::new()]);
}
