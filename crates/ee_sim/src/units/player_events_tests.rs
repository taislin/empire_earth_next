use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alert {
    Show(i32, i32),
    Hide(i32, i32),
    Local,
    StopPing,
    Playing,
    Play(AlertSound),
    Ping(i32, i32),
    Text(i32),
}

struct Log {
    player: bool,
    local: bool,
    playing: bool,
    ops: Vec<Alert>,
}

impl Log {
    fn new() -> Self {
        Log { player: true, local: true, playing: false, ops: Vec::new() }
    }
}

impl EventHost for Log {
    fn has_player(&self) -> bool {
        self.player
    }
    fn sight(&mut self, e: &EeUnitsPlayerEvent, show: bool) {
        self.ops.push(if show { Alert::Show(e.x, e.y) } else { Alert::Hide(e.x, e.y) });
    }
    fn is_local(&mut self) -> bool {
        self.ops.push(Alert::Local);
        self.local
    }
    fn playing(&mut self) -> bool {
        self.ops.push(Alert::Playing);
        self.playing
    }
    fn play(&mut self, sound: AlertSound) {
        self.ops.push(Alert::Play(sound));
    }
    fn ping(&mut self, x: i32, y: i32) {
        self.ops.push(Alert::Ping(x, y));
    }
    fn stop_ping(&mut self) {
        self.ops.push(Alert::StopPing);
    }
    fn text(&mut self, id: i32) {
        self.ops.push(Alert::Text(id));
    }
}

const NONE: (i32, i32) = (-10000, -10000);

#[test]
fn an_attack_shares_its_location_and_is_announced_with_a_ping() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    l.add(&mut h, (10, 10), (12, 13), 1, -1, false);
    assert_eq!(
        h.ops,
        [
            Alert::Show(12, 13),
            Alert::Local,
            Alert::StopPing,
            Alert::Local,
            Alert::Playing,
            Alert::Play(AlertSound::UnderAttack),
            Alert::Ping(10, 10)
        ]
    );
    assert!(l.events[0].1.active);
    assert_eq!(l.events[0].1.time, 15000.0);
    assert_eq!(l.ping, 10000.0);
    assert_eq!(l.current, Some(l.events[0].0));
}

#[test]
fn a_garrison_message_shows_its_text_and_a_flare_pings_longer_without_a_sound_while_one_plays() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    h.playing = true;
    l.add(&mut h, (1, 1), NONE, 2, 0x274e, false);
    assert_eq!(*h.ops.last().unwrap(), Alert::Text(0x274e));
    assert!(!h.ops.iter().any(|event| matches!(event, Alert::Play(_))));
    assert_eq!(l.events[0].1.time, 5000.0);
    l.add(&mut h, (50, 50), NONE, 3, -1, true);
    assert_eq!(l.ping, 20000.0);
    // not the local player: nothing announced
    let mut other = Log::new();
    other.local = false;
    l.add(&mut other, (90, 90), NONE, 3, -1, true);
    assert_eq!(other.ops, [Alert::Local, Alert::Local]);
}

#[test]
fn a_nearby_event_of_the_type_keeps_the_new_one_silently_until_it_has_expired() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    l.add(&mut h, (10, 10), NONE, 2, 5, false);
    h.ops.clear();
    // within squared 110 (7, 7 away: 98): made, the old one still running
    l.add(&mut h, (17, 17), NONE, 2, 6, false);
    assert_eq!(l.events.len(), 2);
    assert!(h.ops.is_empty(), "a type 2 event makes no world call and the fold announces nothing");
    // the old one was the current one: the new one is
    assert_eq!(l.current, Some(l.events[0].0));
    // the nearest match (the newest, at the same tile) expired: dropped, the new one current and announced
    l.events[0].1.time = 0.0;
    l.add(&mut h, (17, 17), NONE, 2, 7, false);
    assert_eq!(l.events.len(), 2);
    assert_eq!(l.events[0].1.text, 7);
    assert_eq!(l.current, Some(l.events[0].0));
    assert_eq!(*h.ops.last().unwrap(), Alert::Text(7));
    // further than squared 110: a new event (8, 7 away: 113)
    l.add(&mut h, (25, 24), NONE, 2, 8, false);
    assert_eq!(l.events.len(), 3);
}

#[test]
fn an_attack_event_stops_sharing_five_seconds_in_and_at_its_end() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    l.add(&mut h, (1, 1), (2, 2), 1, -1, true);
    h.ops.clear();
    l.tick(&mut h, 4000.0);
    assert!(l.events[0].1.active);
    l.tick(&mut h, 1500.0);
    assert!(!l.events[0].1.active);
    assert!(h.ops.contains(&Alert::Hide(2, 2)));
    assert_eq!(l.events[0].1.time, 9500.0);
    assert!(!h.ops.contains(&Alert::StopPing));
    // the ping runs out (10 s): the local ping off
    l.tick(&mut h, 5000.0);
    assert!(h.ops.contains(&Alert::StopPing));
}

#[test]
fn expired_events_past_fifteen_are_trimmed_from_the_back() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    for i in 0..18 {
        l.add(&mut h, (i * 100, 0), NONE, 3, -1, true);
    }
    l.events[17].1.time = -1.0;
    l.events[16].1.time = -1.0;
    l.events[14].1.time = -1.0;
    l.tick(&mut h, 0.0);
    // 17 and 16 dropped, 15 still running stops the trim
    assert_eq!(l.events.len(), 16);
}

#[test]
fn the_next_event_is_the_current_one_then_the_newest_in_turn() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    assert_eq!(l.next_event(), None);
    l.add(&mut h, (1, 0), NONE, 3, -1, true);
    l.add(&mut h, (2, 0), NONE, 3, -1, true);
    l.add(&mut h, (3, 0), NONE, 3, -1, true);
    // the current (the newest), then index 1, 2, then 0 again
    let order: Vec<i32> = (0..4).map(|_| l.next_event().unwrap().source_x).collect();
    assert_eq!(order, [3, 2, 1, 3]);
    assert_eq!(l.current, None);
}

#[test]
fn hide_show_clear_and_repair() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    l.add(&mut h, (1, 1), (5, 5), 1, -1, true);
    l.add(&mut h, (2, 2), NONE, 2, -1, true);
    h.ops.clear();
    l.show(&mut h, false);
    assert_eq!(h.ops, [Alert::Hide(5, 5)]);
    l.show(&mut h, true);
    assert_eq!(h.ops, [Alert::Hide(5, 5), Alert::Show(5, 5)]);
    l.repair(&mut h);
    assert_eq!(h.ops.len(), 3);
    // the destructor's clear has no player: the events dropped, no world call
    let mut none = Log::new();
    none.player = false;
    l.clear(&mut none);
    assert!(l.events.is_empty() && none.ops.is_empty() && l.current.is_none());
}

/// A file of words (as player_stats_tests.rs).
use crate::units::save_prim::WordFile as File;
#[test]
fn a_save_loads_back_equal() {
    let mut l = EeUnitsPlayerEvents::default();
    let mut h = Log::new();
    l.add(&mut h, (1, 2), (3, 4), 1, -1, true);
    l.add(&mut h, (5, 6), NONE, 2, 77, true);
    let mut f = File::default();
    assert_eq!(save(&l, &mut f), 0);
    assert_eq!(f.words.len(), 1 + 2 * 8);
    let mut m = EeUnitsPlayerEvents::default();
    assert_eq!(load(&mut m, &mut f), 0);
    let a: Vec<_> = l.events.iter().map(|x| x.1).collect();
    let b: Vec<_> = m.events.iter().map(|x| x.1).collect();
    assert_eq!(a, b);
    // a short file: the event pushed with what was read
    let mut g = File { words: vec![1, 9, 8, 1], at: 0 };
    let mut n = EeUnitsPlayerEvents::default();
    assert_eq!(load(&mut n, &mut g), 0);
    assert_eq!(n.events[0].1, EeUnitsPlayerEvent { source_x: 9, source_y: 8, kind: 1, ..Default::default() });
}

#[test]
fn the_digest_follows_the_captures_words() {
    let mut l = EeUnitsPlayerEvents::default();
    let empty = l.digest();
    let mut h = Log::new();
    l.add(&mut h, (1, 2), NONE, 3, -1, true);
    assert_ne!(l.digest(), empty);
    // an empty list: the count 0, the current -1, the index 0, the ping 0.0
    let mut x: u64 = 0xcbf29ce484222325;
    for w in [0u32, u32::MAX, 0, 0] {
        for b in w.to_le_bytes() {
            x = (x ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(empty, x);
}

#[derive(Debug)]
struct AddingAlerts(u64);

impl PlayerAlerts for AddingAlerts {
    fn tile(&mut self, _: i32, _: i32, _: bool) {}
    fn playing(&self) -> bool {
        false
    }
    fn play(&mut self, _: AlertSound) {}
    fn ping(&mut self, x: i32, y: i32) {
        if (x, y) == (40, 40) {
            let player = self.0;
            player_add_from(player, (80, 80), NONE, 3, -1).expect("a live player");
            assert_eq!(
                crate::units::player::with_player(player, |pl| pl.events.deferred.as_ref().map(Vec::len)),
                Some(Some(1)),
                "the nested event is pending while the list is out"
            );
        }
    }
    fn stop_ping(&mut self) {}
    fn text(&mut self, _: i32) {}
    fn shutdown(&mut self) {}
}

/// An event added by a host call made inside an operation on the player's own list (here another add, whose host
/// calls are the same as a tick's) lands on the list once the operation is done; it was dropped while the list was
/// out of the World. Runs through the World lock.
#[test]
fn an_event_added_during_the_lists_own_operation_is_kept() {
    let p = crate::world::game_hooks::with_world_mut(|w| {
        let mut pl = Box::new(crate::world::player::Player::new());
        pl.events = EeUnitsPlayerEventList::new(AddingAlerts(pl.as_handle()));
        w.register_unplaced_player(pl)
    });
    // Unplaced players have no current viewer. Use a null owner to deliver
    // the outer alert locally. Its nested add still targets the actual player.
    player_add(p, (1, 1), 3, 0, -1, false).unwrap();
    let tiles = || {
        crate::units::player::with_player(p, |pl| {
            pl.events
                .events
                .as_ref()
                .map(|l| l.events.iter().map(|(_, e)| (e.source_x, e.source_y)).collect::<Vec<_>>())
        })
        .flatten()
        .unwrap_or_default()
    };
    assert_eq!(tiles(), [(1, 1)]);
    player_add(p, (40, 40), 3, 0, -1, false).unwrap();
    assert_eq!(tiles(), [(80, 80), (40, 40), (1, 1)]);
    // the list's own operations run with the list out of the World as well
    clear(p, true).unwrap();
    assert_eq!(tiles(), []);
    assert!(crate::units::player::with_player(p, |pl| pl.events.deferred.is_none()).unwrap());
    let mut player = crate::world::game_hooks::with_world_mut(|w| w.take_player_by_addr(p as usize)).unwrap();
    player.events.shutdown();
    assert!(player.events.events.is_none());
    assert!(player.events.alerts.is_none());
    player.events.shutdown();
}

#[test]
fn event_visibility_requires_two_present_allies_sharing_sight() {
    use crate::{ids::PlayerId, world::Player};
    let mut world = crate::World::default();
    let [a, b] = [1, 2].map(|id| {
        let mut pl = Box::new(Player::new());
        pl.rts.mPlayerID = id as _;
        pl.saved.mSharedLOS = true;
        pl.saved.mEnemies.fill(0);
        let handle = pl.as_handle();
        world.set_player(PlayerId::new(id).unwrap(), pl);
        handle
    });
    assert!(allied_sight(&world, a, b));
    let id = PlayerId::new(2).unwrap();
    world.player_mut(id).unwrap().saved.mEnemies[1] = 1;
    assert!(!allied_sight(&world, a, b));
    assert!(!allied_sight(&world, b, a));
    world.player_mut(id).unwrap().saved.mEnemies[1] = 0;
    world.player_mut(id).unwrap().saved.mSharedLOS = false;
    assert!(!allied_sight(&world, a, b));
    world.take_player(id);
    assert!(!allied_sight(&world, a, b));
}

#[test]
fn alerts_resolve_owner_and_distinguish_a_projectile_from_a_converter() {
    use crate::world::{Player, Unit};
    let mut w = crate::World::new();
    let player = Box::new(Player::new());
    let handle = player.as_handle();
    let slot = crate::ids::PlayerId::new(1).unwrap();
    w.set_player(slot, player);
    let mut victim = Unit::new(false);
    victim.rts.mPlayer = Some(slot);
    victim.rts.mTileX = 7;
    victim.rts.mTileY = 8;
    let mut source = Box::new(Unit::new(true));
    source.rts.mTileX = -5;
    source.rts.mTileY = 6;
    let (id, attacker) = w.units_mut().insert(source, false);
    let text = UnitAlert::Text(19).prepare(&w, &victim).unwrap();
    assert_eq!((text.player, text.kind, text.text, text.from), (handle, 2, 19, (-10000, -10000)));
    let damage = UnitAlert::Attack(attacker).prepare(&w, &victim).unwrap();
    assert_eq!((damage.tile, damage.from), ((7, 8), (7, 8)));
    assert_eq!(UnitAlert::Conversion(attacker).prepare(&w, &victim).unwrap().from, (-5, 6));
    let mut container = Box::new(Unit::new(true));
    container.rts.mTileX = 21;
    container.rts.mTileY = 22;
    let carrier = w.units_mut().insert(container, false).0;
    let owner = w.units_mut().insert(Box::new(Unit::new(true)), false).0;
    w.units_mut().get_mut(owner).unwrap().complex.mContainer = Some(carrier);
    let u = w.units_mut().get_mut(id).unwrap();
    u.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(id.to_raw());
    u.unit.mComplexUnit = Some(id);
    u.complex.mOwner = Some(owner);
    assert_eq!(UnitAlert::Attack(attacker).prepare(&w, &victim).unwrap().from, (21, 22));
    victim.rts.mTileX = -10000;
    assert!(UnitAlert::Attack(attacker).prepare(&w, &victim).is_none());
    assert!(UnitAlert::Conversion(attacker).prepare(&w, &victim).is_some());
    w.units_mut().remove(id);
    assert!(UnitAlert::Conversion(attacker).prepare(&w, &victim).is_none());
}

#[test]
fn unit_alert_reserves_the_correct_list_and_defers_nested_messages() {
    use crate::world::{Player, Unit};
    let mut w = crate::World::new();
    let mut player = Box::new(Player::new());
    let handle = player.as_handle();
    let slot = crate::ids::PlayerId::new(3).unwrap();
    player.events = EeUnitsPlayerEventList::new(AddingAlerts(handle));
    w.set_player(slot, player);
    let mut unit = Box::new(Unit::new(false));
    unit.rts.mPlayer = Some(slot);
    unit.rts.mTileX = 10;
    unit.rts.mTileY = 11;
    let (_, u) = w.units_mut().insert(unit, false);
    assert!(UnitAlert::Conversion(0).begin(&mut w, u).is_none());
    assert!(w.player(slot).unwrap().events.deferred.is_none());
    let (ListAccess::Owned { owner, mut list }, add) = UnitAlert::Text(4).begin(&mut w, u).unwrap() else {
        panic!("first event must own list")
    };
    assert_eq!(owner, handle);
    assert_eq!((add.tile, add.player), ((10, 11), handle));
    for text in [5, 6] {
        assert!(matches!(UnitAlert::Text(text).begin(&mut w, u), Some((ListAccess::Queued, _))));
    }
    let deferred = w.player(slot).unwrap().events.deferred.as_ref().unwrap();
    assert_eq!(deferred.iter().map(|e| e.text).collect::<Vec<_>>(), [5, 6]);
    list.shutdown();
}
