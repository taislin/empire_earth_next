use super::*;

#[derive(Debug, PartialEq)]
enum Event {
    Forward(u64, Hit),
    Adjusted,
    Attacker(u64),
    BadlyHurt,
    Taken(u32, i32),
    Dealt(u32, i32),
    From(i32, i32),
    DamageEffect,
    Sparks,
    Blood,
    Points(i32),
    Timers,
    Loss(u32, i32),
    Kill,
    Explosion,
    Ping,
    Refresh,
}
use Event::*;

#[derive(Default)]
struct Mock {
    state: Defense,
    loss: super::Loss,
    icbm: bool,
    local: bool,
    events: Vec<Event>,
}

impl Combatant for Mock {
    type Panel = ();
    fn defense(&mut self, hit: Hit) -> (Defense, i32) {
        let damage = if self.state.uses_modifiers(hit) {
            self.events.push(Adjusted);
            hit.damage - 2
        } else {
            hit.damage
        };
        (self.state, damage)
    }
    fn forward(&mut self, previous: u64, hit: Hit) {
        self.events.push(Forward(previous, hit))
    }
    fn enemy_target(&self, attacker: u64) -> Option<u64> {
        (attacker == 8).then_some(51)
    }
    fn remember_attacker(&mut self, target: u64) -> bool {
        self.events.push(Attacker(target));
        true
    }
    fn calculate(&mut self, hit_points: i32, damage: i32) -> crate::combat::EeCombatHitPointsOut {
        crate::combat::hit_points(&crate::combat::EeCombatHitPointsIn { hit_points, damage, max_hit_points: 100 })
    }
    fn badly_hurt(&mut self) {
        self.events.push(BadlyHurt)
    }
    fn damage_taken(&mut self, player: u32, damage: i32) {
        self.events.push(Taken(player, damage))
    }
    fn dealt(&mut self, player: u32, damage: i32) {
        self.events.push(Dealt(player, damage))
    }
    fn attack_event(&mut self, attacker: u64) {
        let (x, y) = event_origin((10, 11), (attacker != 0).then_some((3, 4)));
        self.events.push(From(x, y))
    }
    fn damage_effect(&mut self, _: i32) {
        self.events.push(DamageEffect)
    }
    fn impact(&mut self, sparks: bool) {
        self.events.push(if sparks { Sparks } else { Blood })
    }
    fn store_points(&mut self, points: i32, reset_timers: bool) {
        self.events.push(Points(points));
        if reset_timers {
            self.events.push(Timers);
        }
    }
    fn loss(&self, attacker: u32) -> super::Loss {
        super::Loss { credited_player: u64::from(attacker), ..self.loss }
    }
    fn record_loss(&mut self, player: u64, series: i32) {
        self.events.push(Event::Loss(player as u32, series))
    }
    fn kill(&mut self) {
        self.events.push(Kill)
    }
    type Explosion = ();
    fn kind(&self) -> (u32, Self::Explosion) {
        (if self.icbm { CP_ICBM } else { 0 }, ())
    }
    fn explode(&mut self, _: Self::Explosion) {
        self.events.push(Explosion)
    }
    fn current(&self) -> bool {
        self.local
    }
    fn selected_panel(&self) -> Option<Self::Panel> {
        self.local.then_some(())
    }
    fn resource(&self) -> bool {
        self.loss.category == RESOURCE
    }
    fn ping(&mut self) {
        self.events.push(Ping)
    }
    fn refresh_selection(&mut self, _: Self::Panel) {
        self.events.push(Refresh)
    }
}

fn alive() -> Mock {
    Mock { state: Defense { points: 100, complex: true, ..Default::default() }, ..Default::default() }
}
const HIT: Hit = Hit { attacker: 8, damage: 10, player: 2, mode: 1 };

#[test]
fn a_linked_part_passes_the_hit_to_its_first_part() {
    let mut h = alive();
    h.state.previous = 9;
    take_hit(&mut h, HIT);
    assert_eq!(h.events, [Forward(9, HIT)]);
}

#[test]
fn a_cinematic_hit_only_sparks() {
    let mut h = alive();
    h.state.visual_only = true;
    take_hit(&mut h, HIT);
    assert_eq!(h.events, [Sparks]);
    h.events.clear();
    h.state.points = 0;
    take_hit(&mut h, HIT);
    assert!(h.events.is_empty());
}

#[test]
fn an_enemy_hit_adjusts_the_damage_and_remembers_the_attacker() {
    let mut h = alive();
    take_hit(&mut h, HIT);
    assert_eq!(
        h.events,
        [Adjusted, Attacker(51), Taken(2, 8), Dealt(2, 8), From(3, 4), DamageEffect, Blood, Points(92), Timers]
    );
}

#[test]
fn a_ground_hit_skips_the_modifiers() {
    let mut h = alive();
    take_hit(&mut h, Hit { damage: 10, mode: 2, ..Default::default() });
    assert_eq!(h.events, [Taken(0, 10), From(10, 11), DamageEffect, Sparks, Points(90), Timers]);
    assert_eq!(event_origin((10, 11), Some((-1, 5))), (10, 11));
}

#[test]
fn a_killing_hit_kills_and_counts_the_loss() {
    let mut h = alive();
    h.icbm = true;
    h.local = true;
    h.loss = super::Loss { category: 3, complex_category: GATE, owner: 3, first: 0, ..Default::default() };
    take_hit(&mut h, Hit { attacker: 0, damage: 200, player: 2, mode: 2 });
    assert_eq!(
        h.events,
        [
            BadlyHurt,
            Taken(2, 200),
            Dealt(2, 200),
            From(10, 11),
            Event::Loss(2, 2),
            Kill,
            Points(0),
            Explosion,
            Ping,
            Refresh
        ]
    );
}

#[test]
fn a_dead_resource_just_drops_to_zero() {
    let mut h = alive();
    h.loss.category = RESOURCE;
    take_hit(&mut h, Hit { attacker: 0, damage: 200, player: 2, mode: 2 });
    assert_eq!(h.events, [BadlyHurt, Taken(2, 200), Dealt(2, 200), From(10, 11), Points(0)]);
}
