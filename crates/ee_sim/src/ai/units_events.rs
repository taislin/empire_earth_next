//! Unit notifications resolve the unit and its linked records in the same World
//! as the receiving player's state. Only scalar values survive the read phase.
use super::units_state::*;
use super::CpHandle;
use crate::world::{ClassView, PlayerView, UnitView};
use crate::World;

pub(super) const CAT_LAND_CITIZEN: u64 = 6;
pub(super) const CAT_NAVAL_CITIZEN: u64 = 0x16;
pub(super) const NO_TILE: i64 = -10000;

/// `EEUnitClass::IsBuilding`: the class body table's answer for its category.
pub(super) fn is_building(c: &ClassView<'_>) -> bool {
    let k = c.category();
    crate::units::cls_dispatch::is_building(k as usize)
}

pub(super) enum Notice {
    Damage { attacker_player: i32, amount: i32, lost: i32 },
    Dealt(i32),
    Taken,
    Status(i32),
}

pub(super) enum Event<'a> {
    Swaps(&'a [(u64, u64)]),
    Unit(u64, Notice),
    Player { kind: i32, player: i32, x: i32, y: i32 },
}

/// Unlike direct notifications, damage credit arrives as a player slot.
/// Check the published player count, then resolve the installed player and
/// its AI state in the same World that will record the event.
pub(super) enum Notification<'a> {
    To(CpHandle, Event<'a>),
    Dealt { attacker: crate::ids::PlayerId, victim: u64, amount: i32 },
}

impl<'a> Notification<'a> {
    pub(super) fn resolve(self, world: &World, player_count: u64) -> Option<(CpHandle, Event<'a>)> {
        match self {
            Self::To(cp, event) => Some((cp, event)),
            Self::Dealt { attacker, victim, amount } => {
                if victim == 0 || u64::from(attacker.raw()) >= player_count {
                    return None;
                }
                let player = world.player(attacker)?;
                player.computer()?.objects.mUnitsState?;
                let receiver = player.objects.mComputerPlayer.raw() as u64;
                (receiver != 0).then_some((CpHandle(receiver), Event::Unit(victim, Notice::Dealt(amount))))
            }
        }
    }
}

/// Use the published seats to decide hostility. The damage timer belongs to
/// the player even if the hit has no victim unit or script state.
#[cfg(not(test))]
impl crate::units::player_native::PlayerMutation for Notification<'_> {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        let view = crate::world::WorldView::from_world(world);
        let Some((me, mut event)) = self.resolve(world, view.map_or(0, |v| v.num_players())) else { return };
        let now = view.map_or(0, |v| v.game_time() as i32);
        let gaia = match &mut event {
            Event::Unit(_, Notice::Status(_)) | Event::Player { .. } | Event::Swaps(_) => Some(0),
            Event::Unit(_, notice) => view.map(|header| {
                if let Notice::Damage { attacker_player, amount, lost } = notice {
                    if *attacker_player > 0
                        && (*attacker_player as u64) < header.num_players()
                        && PlayerView::from_world_handle(world, me.0).is_some_and(|owner| {
                            header
                                .player(*attacker_player as usize)
                                .is_some_and(|p| p.handle() != owner.handle() && owner.enemy(p.id() as usize) != 0)
                        })
                    {
                        *lost = *amount;
                    }
                }
                header.player(0).map_or(0, |p| p.handle())
            }),
        };
        event.deliver(world, me, gaia, now);
    }
}

impl Event<'_> {
    fn deliver(self, world: &mut World, me: CpHandle, gaia: Option<u64>, now: i32) {
        if let Self::Unit(handle, Notice::Damage { .. }) = &self {
            let cp =
                world.player_by_handle_mut(me.0).expect("registered player").computer_mut().expect("computer player");
            cp.fields.mLastDamagedTime = now;
            if *handle == 0 {
                return;
            }
        }
        if let Some(gaia) = gaia {
            self.record(world, me, gaia, now);
        }
    }

    pub(super) fn record(self, world: &mut World, cp: CpHandle, gaia: u64, now: i32) {
        match self {
            Self::Swaps(swaps) => {
                let Some(state_id) = cp.units_key(world) else { return };
                // Preserve pair order, including chains of swaps within a single tick.
                let notifications: Vec<_> = swaps
                    .iter()
                    .filter_map(|&(old, new)| {
                        let old = UnitView::from_world_handle(world, old)?;
                        let new = UnitView::from_world_handle(world, new)?;
                        let mine = |u: UnitView<'_>| u.player_in(world).is_some_and(|p| p.handle() == cp.0);
                        let new_mine = mine(new);
                        if !new_mine && !mine(old) {
                            return None;
                        }
                        let ty = new.class_in(world).map_or(0, |c| c.unit_type() as i32);
                        Some((old.id() as i32, new.id() as i32, new_mine, ty))
                    })
                    .collect();
                if let Some(state) = world.ai_units_states_mut().get_mut(state_id) {
                    state.on_swaps(notifications, now);
                }
            }
            Self::Player { kind, player, x, y } => {
                let Some(key) = cp.units_key(world) else { return };
                if let Some(state) = world.ai_units_states_mut().get_mut(key) {
                    let (x, y) = if kind == EV_FLARE { (x, y) } else { (-1, 0) };
                    state.event_add(kind, 0, player, x, y, now);
                }
            }
            Self::Unit(handle, notice) => {
                let Some(id) = world.units().id_of_handle(handle) else { return };
                notice.record(world, cp, id, gaia, now);
            }
        }
    }
}

fn on_map(world: &World, u: &UnitView<'_>) -> bool {
    u.tile_xy().0 != NO_TILE && u.tile_in(world).is_some()
}

fn attacker_id(world: &World, me: &PlayerView<'_>, gaia: u64, victim: Option<UnitView<'_>>, living_only: bool) -> i32 {
    let Some(a) = victim.and_then(|u| u.last_attacker_id()).and_then(|id| UnitView::from_world_id(world, id)) else {
        return 0;
    };
    if living_only && a.hit_points() <= 0 {
        return 0;
    }
    let friendly = a
        .player_in(world)
        .is_some_and(|p| p.handle() == me.handle() || (p.handle() != gaia && me.enemy(p.id() as usize) == 0));
    if friendly
        || (a.tile_xy().0 != NO_TILE
            && a.tile_in(world).is_some_and(|t| t.visibility(me.id() as usize) > 1 || me.sees_all()))
    {
        a.id() as i32
    } else {
        0
    }
}

impl Notice {
    pub(super) fn record(self, world: &mut World, cp: CpHandle, unit: crate::ids::UnitId, gaia: u64, now: i32) {
        let Some(u) = UnitView::from_world_id(world, unit) else { return };
        let Some(player) = world.player_by_handle(cp.0) else { return };
        let Some(key) = player.computer().and_then(|c| c.objects.mUnitsState) else { return };
        let me = PlayerView::from_player(player);
        let id = u.id() as i32;
        match self {
            Self::Damage { attacker_player, amount, lost } => {
                let attacker = attacker_id(world, &me, gaia, u.complex_unit_in(world), true);
                let citizen =
                    u.class_in(world).is_some_and(|c| matches!(c.category(), CAT_LAND_CITIZEN | CAT_NAVAL_CITIZEN));
                let (x, y) = u.tile_xy();
                let mapped = on_map(world, &u);
                if let Some(s) = world.ai_units_states_mut().get_mut(key) {
                    s.on_damage(id, attacker_player, amount, lost, attacker, citizen, mapped, x as i32, y as i32, now);
                }
            }
            Self::Dealt(amount) => {
                let Some(p) = u.player_in(world) else { return };
                if p.handle() == me.handle() || p.handle() == gaia || me.enemy(p.id() as usize) == 0 {
                    return;
                }
                let (x, y) = u.tile_xy();
                let mapped = on_map(world, &u);
                if let Some(s) = world.ai_units_states_mut().get_mut(key) {
                    s.trade(mapped, x as i32, y as i32, 0, amount, now);
                }
            }
            Self::Taken => {
                // Kill calls UnitTaken before setting hit points to zero. A live
                // unit has only converted if its owner has already changed.
                let killer = attacker_id(world, &me, gaia, u.is_complex().then_some(u), false);
                let converted = u.hit_points() > 0 && u.player_in(world).is_some_and(|p| p.handle() != me.handle());
                let unit_type = u.class_in(world).map_or(-1, |c| c.unit_type() as i32);
                if let Some(s) = world.ai_units_states_mut().get_mut(key) {
                    s.event_add(if converted { EV_CONVERTED } else { EV_DIED }, id, killer, unit_type, 0, now);
                    s.held.remove(&id);
                }
            }
            Self::Status(kind) => {
                let unit_type = match (kind, u.class_in(world)) {
                    (EV_CREATED, Some(c)) => c.unit_type() as i32,
                    (EV_BUILT, Some(c)) if is_building(&c) => c.unit_type() as i32,
                    (EV_IDLE, class) => class.map_or(0, |c| c.unit_type() as i32),
                    _ => return,
                };
                if let Some(s) = world.ai_units_states_mut().get_mut(key) {
                    if kind != EV_IDLE || s.held.contains(&id) {
                        s.event_add(kind, id, 0, unit_type, 0, now);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ClassId, PlayerId, TilePos};
    use crate::world::{Map, Player, Unit, UnitClass};

    #[test]
    fn swapped_handles_follow_ownership_and_order_before_callbacks() {
        let mut world = World::new();
        let player = Box::new(Player::new_computer());
        let cp = CpHandle(player.as_handle());
        let me = PlayerId::new(1).unwrap();
        world.set_player(me, player);
        let mut add = |id, owner| {
            let mut unit = Box::new(Unit::new(true));
            unit.rts.mObjectKind.mValue = 2;
            unit.rts.mUnitID = id;
            unit.rts.mPlayer = owner;
            world.units_mut().insert(unit, false).1
        };
        let a = add(41, Some(me));
        let b = add(42, Some(me));
        let c = add(43, None);
        let swaps = [(0, a), (c, c), (a, b), (b, c)];
        Event::Swaps(&swaps).record(&mut world, cp, 0, 1);
        assert!(cp.units_in(&world).is_none());
        let key = cp.ensure_units(&mut world);
        world.ai_units_states_mut().get_mut(key).unwrap().held.insert(41);
        Event::Swaps(&swaps).record(&mut world, cp, 0, 2);
        let state = cp.units_in(&world).unwrap();
        assert!(state.held.is_empty());
        assert_eq!(
            state.events.iter().map(|e| (e.unit, e.other, e.time)).collect::<Vec<_>>(),
            [(41, 42, 2), (42, 43, 2)]
        );
    }

    #[test]
    fn damage_always_stamps_the_player_even_when_there_is_no_unit_to_notify() {
        let mut world = World::new();
        let cp = CpHandle(world.register_unplaced_player(Box::new(Player::new_computer())));
        let hit = |unit| Event::Unit(unit, Notice::Damage { attacker_player: 0, amount: 2, lost: 0 });
        hit(0).deliver(&mut world, cp, None, -8);
        assert_eq!(world.player_by_handle(cp.0).unwrap().computer().unwrap().fields.mLastDamagedTime, -8);
        assert!(cp.units_in(&world).is_none());
        cp.ensure_units(&mut world);
        hit(0).deliver(&mut world, cp, Some(0), 42);
        assert_eq!(world.player_by_handle(cp.0).unwrap().computer().unwrap().fields.mLastDamagedTime, 42);
        assert!(cp.units_in(&world).unwrap().events.is_empty());
    }

    #[test]
    fn damage_credit_requires_a_published_player_and_live_computer_state() {
        use crate::units::player_objects::ComputerPlayerHandle;
        let mut world = World::new();
        let slot = PlayerId::new(2).unwrap();
        let mut player = Box::new(Player::new_computer());
        let cp = CpHandle(player.as_handle());
        player.objects.mComputerPlayer = ComputerPlayerHandle::from_raw(cp.0 as usize);
        world.set_player(slot, player);
        let dealt = || Notification::Dealt { attacker: slot, victim: 12, amount: 7 };
        assert!(dealt().resolve(&world, 3).is_none());
        cp.ensure_units(&mut world);
        assert!(dealt().resolve(&world, 2).is_none());
        let (receiver, event) = dealt().resolve(&world, 3).unwrap();
        assert_eq!(receiver, cp);
        assert!(matches!(event, Event::Unit(12, Notice::Dealt(7))));
        assert!(Notification::To(cp, event).resolve(&world, 0).is_some());
        world.set_player(slot, Box::new(Player::new()));
        assert!(dealt().resolve(&world, 3).is_none());
    }

    #[test]
    fn player_events_keep_flare_coordinates_and_ignore_absent_state() {
        let mut world = World::new();
        let cp = CpHandle(world.register_unplaced_player(Box::new(Player::new_computer())));
        let event = |kind| Event::Player { kind, player: 3, x: 17, y: 41 };
        event(EV_FLARE).record(&mut world, cp, 0, 10);
        assert!(cp.units_in(&world).is_none());
        cp.ensure_units(&mut world);
        event(EV_ATTACK_PLAYER).record(&mut world, cp, 0, 20);
        event(EV_FLARE).record(&mut world, cp, 0, 30);
        let events = &cp.units_in(&world).unwrap().events;
        assert_eq!((events[0].other, events[0].unit_type, events[0].amount, events[0].time), (3, -1, 0, 20));
        assert_eq!((events[1].other, events[1].unit_type, events[1].amount, events[1].time), (3, 17, 41, 30));
    }

    #[test]
    fn events_use_the_supplied_world_and_keep_damage_and_removal_rules_distinct() {
        let mut world = World::new();
        let me = PlayerId::new(1).unwrap();
        let enemy = PlayerId::new(2).unwrap();
        let mut player = Box::new(Player::new_computer());
        player.rts.mPlayerID = 1;
        player.saved.mEnemies[2] = 1;
        let cp = CpHandle(player.as_handle());
        world.set_player(me, player);
        let mut other = Box::new(Player::new());
        other.rts.mPlayerID = 2;
        world.set_player(enemy, other);
        let key = cp.ensure_units(&mut world);
        let state = world.ai_units_states_mut().get_mut(key).unwrap();
        state.held.insert(42);
        state.danger_begin(4, 4);
        let mut map = Box::new(Map::new(1.0));
        map.rts.mSize = 1;
        map.reserve_tiles(1);
        map.reset_grid(1);
        let (index, _) = map.take_next_tile(0.0).unwrap();
        map.set_grid_slot(0, 0, Some(index));
        world.install_map(map);
        let mut class = UnitClass::new();
        class.fields.mCategory = CAT_LAND_CITIZEN as u32;
        class.fields.mUnitType = 55;
        world.unit_classes_mut().insert(ClassId::new(3), class);
        let mut attacker = Box::new(Unit::new(true));
        attacker.rts.mUnitID = 43;
        attacker.rts.mObjectKind.mValue = 2;
        attacker.rts.mPlayer = Some(me);
        attacker.unit.mHitPoints = 0;
        let (attacker_id, _) = world.units_mut().insert(attacker, false);
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mObjectKind.mValue = 2;
        unit.rts.mUnitID = 42;
        unit.rts.mPlayer = Some(me);
        unit.rts.mTile = Some(TilePos::new(0, 0));
        unit.unit.mHitPoints = 1;
        unit.unit.mUnitClass = Some(ClassId::new(3));
        unit.complex.mLastAttacker = Some(attacker_id);
        let (id, handle) = world.units_mut().insert(unit, false);
        world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);

        Event::Unit(handle, Notice::Status(EV_IDLE)).record(&mut world, cp, 0, 10);
        Notice::Damage { attacker_player: 2, amount: 3, lost: 3 }.record(&mut world, cp, id, 0, 20);
        Notice::Dealt(8).record(&mut world, cp, id, 0, 30);
        Notice::Taken.record(&mut world, cp, id, 0, 40);
        Notice::Status(EV_IDLE).record(&mut world, cp, id, 0, 50);
        world.units_mut().get_mut(id).unwrap().rts.mPlayer = Some(enemy);
        Notice::Dealt(5).record(&mut world, cp, id, 0, 60);
        Notice::Taken.record(&mut world, cp, id, 0, 70);
        let state = world.ai_units_states().get(key).unwrap();
        assert_eq!(
            state.events.iter().map(|e| (e.kind, e.time)).collect::<Vec<_>>(),
            [(EV_IDLE, 10), (EV_ATTACKED, 20), (EV_DIED, 40), (EV_CONVERTED, 70)]
        );
        assert_eq!(state.events[1].other, 0);
        assert_eq!(state.events[2].other, 43);
        assert_eq!(state.events[2].unit_type, 55);
        assert_eq!(state.trades.get(&(0, 0)), Some(&(3, 5)));
        assert_eq!(state.hurt, [(0, 20)]);
        assert!(!state.held.contains(&42));
    }
}
