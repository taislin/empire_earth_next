use super::*;

#[derive(Debug, PartialEq)]
enum Event {
    Splash(u64, [f32; 3]),
    Place([f32; 3], bool),
    DeathEffect,
    Sound,
    PhysicsAction(u32),
    Animation(i32),
    DropPath,
    Rot(i32),
    Unload(i32, i32),
    KillCargo,
    Fire,
    Untint,
    Sight(bool),
    ClearHealth,
    Random,
    Chance,
    Cast,
    Start(i32),
    ActionChanged,
    Remains,
    Ground([f32; 3], bool),
    Retarget(u64, u64),
    BaseAction,
    Population(i32),
    Hide,
    Step,
    Orbitals,
    Effects,
    SoundRefresh,
    RotTick,
    Opacity(f32),
    FlightTime(i32),
    Cloak(i32),
    WaterPlane,
}
use Event::*;

#[derive(Default)]
pub(super) struct Shot<'a> {
    _owner: std::marker::PhantomData<&'a ()>,
    state: Flight,
    impact: Impact,
    death_sound: bool,
    rotting_time: i32,
    cargo: u32,
    sight: f32,
    target: AttackTarget,
    attack_location: ([f32; 3], bool),
    charge: i32,
    remains: bool,
    in_set: bool,
    draw: f32,
    chance: f32,
    tick: i32,
    position_z: f32,
    physics: bool,
    after_fire: Option<Flight>,
    after_step: Option<Flight>,
    events: Vec<Event>,
}

impl Shot<'_> {
    fn new(command: u32) -> Self {
        Self { state: Flight { command, ..Default::default() }, ..Default::default() }
    }
    pub(super) fn flight(&self) -> Flight {
        self.state
    }
    pub(super) fn impact(&self) -> Impact {
        self.impact
    }
    pub(super) fn splash(&mut self, _: Provider, effect: u64, at: [f32; 3]) {
        self.events.push(Splash(effect, at));
    }
    pub(super) fn place_for_death(&mut self, at: [f32; 3], project: bool) {
        self.events.push(Place(at, project));
    }
    pub(super) fn death_effect(&mut self, _: Provider, effect: u64) {
        assert_eq!(effect, self.impact.death);
        self.events.push(DeathEffect);
    }
    pub(super) fn death_sound(&mut self) {
        if self.death_sound {
            self.events.push(Sound);
        }
    }
    pub(super) fn physics_action(&mut self, action: u32) {
        self.events.push(PhysicsAction(action));
    }
    pub(super) fn set_animation(&mut self, animation: i32) {
        self.events.push(Animation(animation));
    }
    pub(super) fn drop_path(&mut self) {
        self.events.push(DropPath);
    }
    pub(super) fn begin_rotting(&mut self) {
        self.events.push(Rot(self.rotting_time));
    }
    pub(super) fn unload(&mut self, x: i32, y: i32) {
        self.events.push(Unload(x, y));
    }
    pub(super) fn has_cargo(&self) -> bool {
        self.cargo != 0
    }
    pub(super) fn kill_cargo(&mut self) {
        self.events.push(KillCargo);
    }
    pub(super) fn fire(&mut self) {
        self.events.push(Fire);
        if let Some(next) = self.after_fire.take() {
            self.state = next;
        }
    }
    pub(super) fn untint(&mut self) {
        self.events.push(Untint);
    }
    pub(super) fn sight(&self) -> f32 {
        self.sight
    }
    pub(super) fn sight_here(&mut self, on: bool) {
        self.events.push(Sight(on));
    }
    pub(super) fn clear_health(&mut self) {
        self.state.health = 0;
        self.events.push(ClearHealth);
    }
    pub(super) fn ignition_roll(&mut self) -> Option<IgnitionRoll> {
        self.in_set.then(|| {
            self.events.push(Random);
            IgnitionRoll::from_draw(self.draw)
        })
    }
    pub(super) fn try_fire(&mut self, roll: IgnitionRoll) {
        self.events.push(Chance);
        if roll.succeeds(self.chance) {
            self.events.push(Cast);
        }
    }
    pub(super) fn start_action(&mut self, action: i32) {
        self.events.push(Start(action));
    }
    pub(super) fn action_changed(&mut self) {
        self.events.push(ActionChanged);
    }
    pub(super) fn leaves_remains(&self) -> bool {
        self.remains
    }
    pub(super) fn create_remains(&mut self) {
        self.events.push(Remains);
    }
    pub(super) fn target(&self) -> AttackTarget {
        self.target
    }
    pub(super) fn attack_ground(&mut self, at: [f32; 3], flag: bool) {
        self.events.push(Ground(at, flag));
    }
    pub(super) fn retarget(&mut self, goal: u64, target: u64) {
        self.events.push(Retarget(goal, target));
    }
    pub(super) fn base_action(&mut self) {
        self.events.push(BaseAction);
    }
    pub(super) fn goal_location(&self) -> ([f32; 3], bool) {
        self.attack_location
    }
    pub(super) fn release_population(&mut self) {
        if self.charge > 0 {
            self.events.push(Population(self.charge));
        }
    }
    pub(super) fn hide_minimap(&mut self) {
        self.events.push(Hide);
    }
    pub(super) fn step_physics(&mut self) {
        if self.physics {
            self.events.push(Step);
            if let Some(next) = self.after_step.take() {
                self.state = next;
            }
        }
    }
    pub(super) fn orbitals(&mut self) {
        self.events.push(Orbitals);
    }
    pub(super) fn effects(&mut self) {
        self.events.push(Effects);
    }
    pub(super) fn refresh_sound(&mut self) {
        self.events.push(SoundRefresh);
    }
    pub(super) fn update_rotting(&mut self) {
        self.events.push(RotTick);
    }
    pub(super) fn elapsed(&self) -> i32 {
        self.tick.max(1)
    }
    pub(super) fn position_z(&self) -> f32 {
        self.position_z
    }
    pub(super) fn opacity(&mut self, value: f32) {
        self.events.push(Opacity(value));
    }
    pub(super) fn set_flight(&mut self, value: i32) {
        self.events.push(FlightTime(value));
    }
    pub(super) fn set_cloak(&mut self, value: i32) {
        self.events.push(Cloak(value));
    }
    pub(super) fn water_plane(&mut self) {
        self.events.push(WaterPlane);
    }
}

#[test]
fn a_projectile_hit_on_land() {
    let mut m = Shot::new(A_HIT_TARGET);
    m.state.location = [3.5, 4.5, 0.5];
    m.state.goal = GOAL_ATTACK_UNIT;
    m.impact = Impact { tile_height: 1., death: 8, position: m.state.location, ..Default::default() };
    m.death_sound = true;
    m.sight = 2.;
    m.remains = true;
    projectile_action(&mut m);
    assert_eq!(
        m.events,
        [
            Place([3.5, 4.5, 0.5], true),
            DeathEffect,
            Sound,
            PhysicsAction(2),
            Animation(4),
            DropPath,
            Fire,
            Sight(false),
            ClearHealth,
            Sight(true),
            Start(A_DEAD),
            ActionChanged,
            Remains
        ]
    );
}

#[test]
fn a_splash_uses_the_waterline_but_cargo_uses_the_original_tile() {
    let mut m = Shot::new(A_HIT_TARGET);
    m.state.location = [7.75, 2.25, -0.5];
    m.state.goal = GOAL_ATTACK_GROUND;
    m.state.unit_type = TYPE_PARACHUTE_BOMB;
    m.impact = Impact { tile_height: -1., splash: 10, death: 11, position: m.state.location, ..Default::default() };
    m.cargo = 2;
    projectile_action(&mut m);
    assert_eq!(
        m.events,
        [
            Splash(10, [7.75, 2.25, 0.]),
            PhysicsAction(2),
            Animation(4),
            DropPath,
            Unload(7, 2),
            KillCargo,
            ClearHealth,
            Start(A_DYING),
            ActionChanged
        ]
    );
}

#[test]
fn firing_can_replace_the_goal_before_untint_and_death() {
    let mut m = Shot::new(A_HIT_TARGET);
    m.state.goal = GOAL_ATTACK_GROUND;
    m.state.unit_type = TYPE_BOMB_FOR_SAS;
    m.after_fire = Some(Flight { goal: GOAL_ATTACK_UNIT, ..m.state });
    projectile_action(&mut m);
    assert_eq!(m.events[3..], [Fire, Untint, ClearHealth, Start(A_DEAD), ActionChanged]);
}

#[test]
fn flaming_arrows_draw_once_only_for_eligible_targets_before_reading_the_chance() {
    for (eligible, roll, cast) in [(true, 0.25, true), (true, 0.2501, false), (false, 0., false)] {
        let mut m = Shot::new(A_HIT_TARGET);
        m.state.unit_type = TYPE_FLAMING_ARROW;
        m.in_set = eligible;
        m.draw = roll;
        m.chance = 25.;
        projectile_action(&mut m);
        assert_eq!(m.events.contains(&Cast), cast);
        assert_eq!(m.events.iter().filter(|e| **e == Random).count(), usize::from(eligible));
        if eligible {
            assert_eq!(m.events[5..7], [Random, Chance]);
        } else {
            assert!(!m.events.contains(&Chance));
        }
    }
}

#[test]
fn a_dead_target_leaves_its_tile_but_a_live_target_redirects_to_its_container() {
    for (missile, health, want) in [
        (false, 0, vec![Ground([4., 7., 2.5], false)]),
        (false, 5, vec![Retarget(61, 97)]),
        (true, 0, vec![Start(A_DYING), ActionChanged]),
        (true, 5, vec![Retarget(61, 97)]),
    ] {
        let mut m = Shot::new(A_SELECT_NEW_TARGET);
        m.target = AttackTarget { goal: 61, health, tile: [4., 7., 2.5], container: 97 };
        if missile {
            missile_action(&mut m)
        } else {
            projectile_action(&mut m)
        }
        assert_eq!(m.events, want);
    }
}

#[test]
fn the_other_actions() {
    let mut m = Shot::new(A_UNIT_ROTTING);
    m.rotting_time = 4000;
    projectile_action(&mut m);
    assert_eq!(m.events, [Animation(5), Rot(4000)]);
    let mut m = Shot::new(A_ADVANCE as u32);
    missile_action(&mut m);
    assert_eq!(m.events, [BaseAction]);
    let mut m = Shot::new(A_SWITCH_TO_ATTACK_GROUND);
    m.attack_location = ([1., 2., 3.], true);
    missile_action(&mut m);
    assert_eq!(m.events, [Ground([1., 2., 3.], true), Start(A_ADVANCE), ActionChanged]);
}

#[test]
fn missile_hit_releases_population_after_action_change_and_before_hiding() {
    for (goal, ty, hp, cost, expected) in [
        (GOAL_ATTACK_UNIT, 0, 1, 3, vec![Fire, Start(A_DEAD), ActionChanged, Population(3), Hide]),
        (GOAL_ATTACK_GROUND, TYPE_ICBM, 0, 0, vec![Start(A_DEAD), ActionChanged, Hide]),
        (GOAL_ATTACK_GROUND, 0, 1, 0, vec![Fire]),
    ] {
        let mut m = Shot::new(A_HIT_TARGET);
        m.state.goal = goal;
        m.state.unit_type = ty;
        m.state.health = hp;
        m.charge = cost;
        missile_action(&mut m);
        assert_eq!(m.events[3..], expected);
    }
}

#[test]
fn a_physics_step_can_change_the_order_and_flight_timer() {
    let mut m = Shot::new(A_ADVANCE as u32);
    m.physics = true;
    m.tick = 50;
    m.after_step = Some(Flight { command: A_UNIT_ROTTING, flight_time: 100, ..Default::default() });
    projectile_update(&mut m);
    assert_eq!(m.events, [Step, Orbitals, Effects, SoundRefresh, RotTick, FlightTime(150)]);
    let mut m = Shot::new(A_FADING_OUT_IN_SPACE);
    m.physics = true;
    m.state.tile_x = OFF_MAP;
    m.position_z = -3.;
    projectile_update(&mut m);
    assert_eq!(m.events, [Orbitals, Effects, SoundRefresh, Opacity(1.0 - -3.0 * -0.16666667), FlightTime(1)]);
}

#[test]
fn the_missile_and_torpedo_ticks() {
    let mut m = Shot::new(0);
    m.state.flight_time = 20;
    m.state.cloak = 1000;
    m.state.location[2] = 0.25;
    m.tick = 40;
    torpedo_update(&mut m);
    assert_eq!(m.events, [Effects, SoundRefresh, FlightTime(0), Cloak(960), WaterPlane]);
    let mut m = Shot::new(0);
    m.state.cloak = i32::MIN;
    missile_update(&mut m);
    assert_eq!(m.events, [Effects, SoundRefresh]);
}
#[test]
fn the_heal_goal_works_each_second() {
    let i = EeCombatHealWorkIn {
        command: A_HEAL_UNIT,
        has_target: 1,
        target_hp: 50,
        same_player: 1,
        elapsed: 980,
        tick_ms: 25,
        healing: 8,
        max_hp: 55,
        ..Default::default()
    };
    assert_eq!(heal_work(&i), EeCombatHealWorkOut { work: 1, elapsed: 5, heal: 1, hit_points: 55 });
    assert_eq!(
        heal_work(&EeCombatHealWorkIn { elapsed: 10, ..i }),
        EeCombatHealWorkOut { work: 1, elapsed: 35, heal: 0, hit_points: 0 }
    );
    for no in [
        EeCombatHealWorkIn { command: 0, ..i },
        EeCombatHealWorkIn { has_target: 0, ..i },
        EeCombatHealWorkIn { cinematic: 1, ..i },
        EeCombatHealWorkIn { target_hp: 0, ..i },
        EeCombatHealWorkIn { same_player: 0, target_enemy_of: 1, ..i },
    ] {
        assert_eq!(heal_work(&no), EeCombatHealWorkOut::default());
    }
    // another player's unit that is not at war with the healer's is healed
    assert_eq!(heal_work(&EeCombatHealWorkIn { same_player: 0, ..i }).heal, 1);
}

#[test]
fn the_shots_plain_reads_come_from_the_unit_store() {
    let mut world = crate::World::new();
    world.combat_records.put_unit(crate::combat::store::EeCombatStoredUnit {
        object: 0x700,
        command: 6002,
        location: [1.0f32.to_bits(), 2.0f32.to_bits(), (-0.5f32).to_bits()],
        goal_kind: -1,
        unit_type: Some(0x2d5),
        hit_points: 12,
        tile_x: -10000,
        rotting_away_time: 300,
        flight_time: 77,
        cloak_timer: 0x8000_0005,
        ..Default::default()
    });
    let record = Flight::read(&world, 0x700);
    assert_eq!(record.command, 6002);
    assert_eq!(record.location, [1., 2., -0.5]);
    assert_eq!((record.goal, record.unit_type, record.health), (-1, 0x2d5, 12));
    assert_eq!((record.tile_x, record.flight_time, record.cloak), (-10000, 77, i32::MIN + 5));
    assert_eq!(Flight::read(&world, 0x701).command, 0);
}
