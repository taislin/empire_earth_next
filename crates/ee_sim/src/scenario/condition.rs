//! A trigger condition's test (`EESMCondition::Evaluate`, `Compare`, `GetPlayerValue`) and the scenario's player
//! choice (`EEScenarioManager::ChoosePlayer`) over the host's reads, in the original's order of reads and draws.

use crate::scenario::ftol;
use crate::scenario::host::ScenarioRead;
use crate::scenario::host::*;

/// `kSMCondition*` (ee_sim scenario::ids).
pub const EE_SCENARIO_CONDITION_ALWAYS_TRUE: u32 = 0;
pub const EE_SCENARIO_CONDITION_OBJECT: u32 = 1;
pub const EE_SCENARIO_CONDITION_PLAYER_ATTRIBUTE: u32 = 2;
pub const EE_SCENARIO_CONDITION_PLAYER_TECHNOLOGY: u32 = 3;
pub const EE_SCENARIO_CONDITION_TRIGGER_ATTRIBUTE: u32 = 4;
pub const EE_SCENARIO_CONDITION_PLAYER_DIPLOMACY: u32 = 5;
pub const EE_SCENARIO_CONDITION_GAME_ATTRIBUTE: u32 = 6;
pub const EE_SCENARIO_CONDITION_CHAT_CONTAINS: u32 = 7;

/// `kSMCompare*`: <, <=, ==, >=, >.
const EE_SCENARIO_K_LESS: u32 = 0;
const EE_SCENARIO_K_LESS_OR_EQUAL: u32 = 1;
const EE_SCENARIO_K_EQUAL: u32 = 2;
const EE_SCENARIO_K_GREATER_OR_EQUAL: u32 = 3;
const EE_SCENARIO_K_GREATER: u32 = 4;

/// `kResource*`: the player's resource indices.
const EE_SCENARIO_K_FOOD: i32 = 2;
const EE_SCENARIO_K_WOOD: i32 = 3;
const EE_SCENARIO_K_STONE: i32 = 4;
const EE_SCENARIO_K_GOLD: i32 = 5;
const EE_SCENARIO_K_IRON: i32 = 6;

/// `kSMConditionGameAttribute`'s time of day factor (0x44605c).
const EE_SCENARIO_K_HOURS_PER_DAY: f32 = -24.0;
/// `kSMPlayerValueMiningLimit`.
const EE_SCENARIO_K_VALUE_MINING_LIMIT: u32 = 61;

/// A condition's settings (`EESMCondition`'s plain members).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioCondition {
    pub kind: u32,
    pub op: u32,
    pub difficulty: u32,
    pub diplomacy: u32,
    pub attribute: u32,
    pub other_attribute: u32,
    pub technology: i32,
    pub amount: u32,
    pub object_index: u32,
    pub player: u32,
    pub other_player: u32,
    pub min_time: u32,
    pub max_time: u32,
    pub hour: u32,
    pub trigger: u32,
    pub is_trigger_on: bool,
    pub has_trigger_fired: bool,
    pub uses_difficulty: bool,
    pub uses_elapsed_time: bool,
    pub uses_hour: bool,
    pub uses_player_attribute: bool,
}

/// `EESMCondition::Compare`: the value against the target under the operator; false for an unknown operator.
pub fn compare(value: u32, op: u32, target: u32) -> bool {
    match op {
        EE_SCENARIO_K_LESS => value < target,
        EE_SCENARIO_K_LESS_OR_EQUAL => value <= target,
        EE_SCENARIO_K_EQUAL => value == target,
        EE_SCENARIO_K_GREATER_OR_EQUAL => value >= target,
        EE_SCENARIO_K_GREATER => value > target,
        _ => false,
    }
}

/// `EEAIRandomShuffle` (Dinkum's `random_shuffle` with the AI's generator): element k swaps with a draw of
/// `GetRandom(0, k)` for k from 1, the first element left alone.
pub fn shuffle<H: Host, T>(host: &mut H, values: &mut [T]) {
    for at in 1..values.len() {
        // the generator's `max(n - 1, 0)` of n = at + 1
        let pick = host.read(ScenarioRead::Random(0, at as i32)) as usize;
        values.swap(at, pick);
    }
}

/// `EEScenarioManager::ChoosePlayer` with its capture record (`listed`: whether the caller takes the players).
pub fn choose_player_recorded<H: Host>(host: &mut H, kind: i32, single: bool, listed: bool) -> (i32, Vec<i32>) {
    let seed = host.read(ScenarioRead::CaptureSeed);
    let (result, players) = choose_player(host, kind, single);
    if seed >= 0 {
        host.players(kind, single, result, if listed { Some(&players) } else { None }, seed as u32);
    }
    (result, players)
}

/// `EEScenarioManager::ChoosePlayer`: a scenario player choice (0 nature, 1/3 a random/every human, 2/4 a
/// random/every computer, 5/6 a random player with/without nature, 7+ player n-6) as the players and the chosen one
/// (-1 for none or a group).
pub fn choose_player<H: Host>(host: &mut H, kind: i32, single: bool) -> (i32, Vec<i32>) {
    let count = host.read(ScenarioRead::NumPlayers) as u32;
    let mut result = -1i32;
    let mut players = Vec::new();
    match kind {
        0 => {
            result = 0;
            players.push(0);
        }
        1..=4 => {
            let op = if kind == 1 || kind == 3 { ScenarioRead::PlayerHuman } else { ScenarioRead::PlayerComputer };
            for i in 1..count {
                if host.read(op(i as i32)) != 0 {
                    players.push(i as i32);
                }
            }
            if !players.is_empty() && (kind == 1 || kind == 2) {
                shuffle(host, &mut players);
                result = players[0];
                if single {
                    players = vec![result];
                }
            }
        }
        5 | 6 => {
            let first = if kind == 5 { 0 } else { 1 };
            for i in first..count {
                players.push(i as i32);
            }
            result = host.read(ScenarioRead::Random(first as i32, count.wrapping_sub(1) as i32)) as i32;
            if single {
                players = vec![result];
            }
        }
        _ => {
            result = kind.wrapping_sub(6);
            if result < count as i32 {
                players.push(result);
            } else {
                result = -1;
            }
        }
    }
    (result, players)
}

/// `EESMCondition::GetPlayerValue`: a player's value for a condition (a resource, a random one, population,
/// units, difficulty, a scenario variable, tribute, a statistic, the mining limit); 0 without the player.
pub fn player_value<H: Host>(host: &mut H, player: i32, kind: u32) -> u32 {
    if host.read(ScenarioRead::PlayerExists(player)) == 0 {
        return 0;
    }
    let resource = |host: &mut H, r: i32| host.read(ScenarioRead::Resource(player, r)) as i32;
    let tribute = |host: &mut H, t: i32| host.read(ScenarioRead::Tribute(player, t)) as u32;
    match kind {
        0 => {
            let pick = host.read(ScenarioRead::Random(2, 6)) as u32;
            player_value(host, player, pick)
        }
        1 => {
            let sum = resource(host, EE_SCENARIO_K_IRON)
                .wrapping_add(resource(host, EE_SCENARIO_K_GOLD))
                .wrapping_add(resource(host, EE_SCENARIO_K_STONE))
                .wrapping_add(resource(host, EE_SCENARIO_K_WOOD))
                .wrapping_add(resource(host, EE_SCENARIO_K_FOOD));
            sum as u32
        }
        2 => resource(host, EE_SCENARIO_K_STONE) as u32,
        3 => resource(host, EE_SCENARIO_K_GOLD) as u32,
        4 => resource(host, EE_SCENARIO_K_WOOD) as u32,
        5 => resource(host, EE_SCENARIO_K_FOOD) as u32,
        6 => resource(host, EE_SCENARIO_K_IRON) as u32,
        7 => host.read(ScenarioRead::Population(player)) as u32,
        8 => host.read(ScenarioRead::PopulationLimit(player)) as u32,
        9 => host.read(ScenarioRead::UnitCount(player)) as u32,
        10 => {
            let d = host.read(ScenarioRead::ComputerDifficulty(player));
            if d < 0 {
                0
            } else {
                d as u32
            }
        }
        11..=20 => host.read(ScenarioRead::Variable(player, (kind - 11) as i32)) as u32,
        // the tributes: food, wood, stone, gold, iron sent [0..4], received [5..9]
        21 => tribute(host, 0),
        22 => tribute(host, 5),
        23 => tribute(host, 1),
        24 => tribute(host, 6),
        25 => tribute(host, 2),
        26 => tribute(host, 7),
        27 => tribute(host, 3),
        28 => tribute(host, 8),
        29 => tribute(host, 4),
        30 => tribute(host, 9),
        _ => {
            if kind.wrapping_sub(30) < 31 {
                host.read(ScenarioRead::Statistic(player, (kind - 30) as i32)) as u32
            } else if kind == EE_SCENARIO_K_VALUE_MINING_LIMIT {
                host.read(ScenarioRead::MiningLimit(player)) as u32
            } else {
                0
            }
        }
    }
}

/// `EESMCondition::Evaluate`: whether the condition holds now.
pub fn evaluate<H: Host>(host: &mut H, c: &EeScenarioCondition) -> bool {
    let mut result = false;
    match c.kind {
        EE_SCENARIO_CONDITION_ALWAYS_TRUE => result = true,
        EE_SCENARIO_CONDITION_OBJECT => {
            result = host.read(ScenarioRead::Object(c.object_index as i32)) == 1;
        }
        EE_SCENARIO_CONDITION_PLAYER_ATTRIBUTE
        | EE_SCENARIO_CONDITION_PLAYER_TECHNOLOGY
        | EE_SCENARIO_CONDITION_PLAYER_DIPLOMACY => result = evaluate_players(host, c),
        EE_SCENARIO_CONDITION_TRIGGER_ATTRIBUTE => {
            result = if !c.has_trigger_fired && !c.is_trigger_on {
                true
            } else {
                host.trigger_state(c.trigger)
                    .is_some_and(|state| (!c.has_trigger_fired || state.fired) && (!c.is_trigger_on || state.on))
            };
        }
        EE_SCENARIO_CONDITION_GAME_ATTRIBUTE => {
            let mut time_result = true;
            if c.uses_elapsed_time {
                let time = host.scenario_time_ms() * 0.001;
                result = c.min_time as f32 <= time && c.max_time as f32 >= time;
                time_result = result;
            }
            if c.uses_hour && time_result {
                let day = host.time_of_day();
                // `unsigned long theHour = (long)(...)`: the cast's 32-bit result, then unsigned arithmetic
                let hour = ftol(day * EE_SCENARIO_K_HOURS_PER_DAY) as u32;
                result = (30u32.wrapping_sub(hour) % 24) >= c.hour;
                time_result = result;
            }
            if c.uses_difficulty && time_result {
                result = host.read(ScenarioRead::Difficulty) as i32 == c.difficulty as i32;
            }
        }
        EE_SCENARIO_CONDITION_CHAT_CONTAINS => {
            result = host.read(ScenarioRead::ChatContains) != 0;
        }
        _ => {}
    }
    result
}

/// The player conditions (attribute, technology, diplomacy) for any or all of the chosen players.
fn evaluate_players<H: Host>(host: &mut H, c: &EeScenarioCondition) -> bool {
    let (chosen, players) = choose_player_recorded(host, c.player as i32, false, true);
    let any = chosen == -1;
    let mut result = false;
    for (i, &p) in players.iter().enumerate() {
        let mut player_result = false;
        if any && result {
            break;
        }
        if c.kind == EE_SCENARIO_CONDITION_PLAYER_DIPLOMACY {
            if host.read(ScenarioRead::PlayerExists(p)) != 0 {
                let (other_chosen, others) = choose_player_recorded(host, c.other_player as i32, false, true);
                let any_other = other_chosen == -1;
                for (j, &q) in others.iter().enumerate() {
                    if any_other {
                        player_result = host.read(ScenarioRead::Enemy(p, q)) as u32 == c.diplomacy;
                        if player_result {
                            break;
                        }
                    } else {
                        if (player_result || j == 0) && host.read(ScenarioRead::Enemy(p, q)) as u32 == c.diplomacy {
                            player_result = true;
                            continue;
                        }
                        player_result = false;
                    }
                }
            }
        } else if c.kind == EE_SCENARIO_CONDITION_PLAYER_ATTRIBUTE {
            let value = player_value(host, p, c.attribute);
            if c.uses_player_attribute {
                let (other_chosen, others) = choose_player_recorded(host, c.other_player as i32, false, true);
                let any_other = other_chosen == -1;
                player_result = false;
                for (j, &q) in others.iter().enumerate() {
                    let other_value = player_value(host, q, c.other_attribute);
                    if any_other {
                        player_result = compare(value, c.op, other_value);
                        if player_result {
                            break;
                        }
                    } else {
                        player_result = (player_result || j == 0) && compare(value, c.op, other_value);
                    }
                }
            } else {
                player_result = compare(value, c.op, c.amount);
            }
        } else if c.kind == EE_SCENARIO_CONDITION_PLAYER_TECHNOLOGY && host.read(ScenarioRead::PlayerExists(p)) != 0 {
            let tech = c.technology;
            if (tech as i64) < host.read(ScenarioRead::EpochCount) {
                player_result = host.read(ScenarioRead::Epoch(p)) >= tech as i64;
            } else {
                player_result = host.technology_available(p, tech);
            }
        }
        if any {
            result = player_result;
            if player_result {
                break;
            }
        } else {
            result = (result || i == 0) && player_result;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A scripted world: players with flags and values, a random stream, a log of every read.
    #[derive(Default)]
    struct World {
        trigger: Option<TriggerState>,
        available: bool,
        time_ms: f32,
        day: f32,
        players: u32,
        exists: Vec<bool>,
        human: Vec<bool>,
        computer: Vec<bool>,
        values: BTreeMap<ScenarioRead, i64>,
        draws: Vec<i64>,
        log: Vec<ScenarioRead>,
    }

    impl Host for World {
        fn trigger_state(&mut self, index: u32) -> Option<TriggerState> {
            assert_eq!(index, 3);
            self.trigger
        }
        fn technology_available(&mut self, player: i32, technology: i32) -> bool {
            assert_eq!((player, technology), (1, 100));
            self.available
        }
        fn scenario_time_ms(&mut self) -> f32 {
            self.time_ms
        }
        fn time_of_day(&mut self) -> f32 {
            self.day
        }
        fn read(&mut self, op: ScenarioRead) -> i64 {
            self.log.push(op);
            match op {
                ScenarioRead::NumPlayers => self.players as i64,
                ScenarioRead::PlayerExists(a) => *self.exists.get(a as usize).unwrap_or(&false) as i64,
                ScenarioRead::PlayerHuman(a) => self.human[a as usize] as i64,
                ScenarioRead::PlayerComputer(a) => self.computer[a as usize] as i64,
                ScenarioRead::CaptureSeed => -1,
                ScenarioRead::Random(a, b) => {
                    let d = self.draws.remove(0);
                    assert!(d >= a as i64 && d <= b as i64, "draw {d} outside {a}..={b}");
                    d
                }
                _ => *self.values.get(&op).unwrap_or(&0),
            }
        }
    }

    fn world() -> World {
        World {
            players: 4,
            exists: vec![true, true, true, false],
            human: vec![false, true, false, false],
            computer: vec![false, false, true, true],
            ..World::default()
        }
    }

    #[test]
    fn compare_takes_the_five_operators_and_nothing_else() {
        assert!(compare(1, 0, 2) && !compare(2, 0, 2));
        assert!(compare(2, 1, 2) && !compare(3, 1, 2));
        assert!(compare(2, 2, 2) && !compare(1, 2, 2));
        assert!(compare(2, 3, 2) && !compare(1, 3, 2));
        assert!(compare(3, 4, 2) && !compare(2, 4, 2));
        assert!(!compare(2, 5, 2) && !compare(0, u32::MAX, 0));
    }

    #[test]
    fn the_shuffle_draws_from_one_up_as_random_shuffle() {
        let mut w = World { draws: vec![0, 2, 1], ..World::default() };
        let mut v = [10, 20, 30, 40];
        shuffle(&mut w, &mut v);
        // at 1: swap with 0; at 2: with 2; at 3: with 1
        assert_eq!(v, [20, 40, 30, 10]);
        assert_eq!(w.log, vec![ScenarioRead::Random(0, 1), ScenarioRead::Random(0, 2), ScenarioRead::Random(0, 3)]);
        let mut one = [7];
        shuffle(&mut w, &mut one);
        assert_eq!(w.log.len(), 3);
    }

    #[test]
    fn choose_player_covers_every_kind() {
        let mut w = world();
        assert_eq!(choose_player(&mut w, 0, false), (0, vec![0]));
        assert_eq!(choose_player(&mut w, 3, false), (-1, vec![1]));
        assert_eq!(choose_player(&mut w, 4, true), (-1, vec![2, 3]));
        w.draws = vec![0];
        assert_eq!(choose_player(&mut w, 2, false), (3, vec![3, 2]));
        w.draws = vec![1];
        assert_eq!(choose_player(&mut w, 2, true), (2, vec![2]));
        // one human: no draw
        let before = w.log.len();
        assert_eq!(choose_player(&mut w, 1, true), (1, vec![1]));
        assert!(!w.log[before..].iter().any(|r| matches!(r, ScenarioRead::Random(_, _))));
        w.draws = vec![2];
        assert_eq!(choose_player(&mut w, 5, false), (2, vec![0, 1, 2, 3]));
        w.draws = vec![3];
        assert_eq!(choose_player(&mut w, 6, true), (3, vec![3]));
        assert_eq!(choose_player(&mut w, 8, false), (2, vec![2]));
        assert_eq!(choose_player(&mut w, 10, false), (-1, vec![]));
        // a negative choice is "player n - 6" as the original computes it
        assert_eq!(choose_player(&mut w, -1, false), (-7, vec![-7]));
        assert!(w.draws.is_empty());
    }

    #[test]
    fn player_values_read_the_original_fields() {
        let mut w = world();
        for (r, v) in [(2, 10), (3, 20), (4, 30), (5, 40), (6, 50)] {
            w.values.insert(ScenarioRead::Resource(1, r), v);
        }
        assert_eq!(player_value(&mut w, 1, 1), 150);
        assert_eq!(player_value(&mut w, 1, 2), 30);
        assert_eq!(player_value(&mut w, 1, 3), 40);
        assert_eq!(player_value(&mut w, 1, 4), 20);
        assert_eq!(player_value(&mut w, 1, 5), 10);
        assert_eq!(player_value(&mut w, 1, 6), 50);
        w.draws = vec![5];
        assert_eq!(player_value(&mut w, 1, 0), 10);
        // no player: no draw
        assert_eq!(player_value(&mut w, 3, 0), 0);
        w.values.insert(ScenarioRead::ComputerDifficulty(2), 2);
        w.values.insert(ScenarioRead::ComputerDifficulty(1), -1);
        assert_eq!(player_value(&mut w, 2, 10), 2);
        assert_eq!(player_value(&mut w, 1, 10), 0);
        w.values.insert(ScenarioRead::Tribute(1, 7), 77);
        assert_eq!(player_value(&mut w, 1, 26), 77);
        w.values.insert(ScenarioRead::Variable(1, 9), 99);
        assert_eq!(player_value(&mut w, 1, 20), 99);
        w.values.insert(ScenarioRead::Statistic(1, 30), 5);
        assert_eq!(player_value(&mut w, 1, 60), 5);
        w.values.insert(ScenarioRead::MiningLimit(1), 12);
        assert_eq!(player_value(&mut w, 1, 61), 12);
        assert_eq!(player_value(&mut w, 1, 62), 0);
        // the sum wraps as the C++ longs do
        w.values.insert(ScenarioRead::Resource(2, 6), -1);
        assert_eq!(player_value(&mut w, 2, 1), u32::MAX);
    }

    fn condition(kind: u32) -> EeScenarioCondition {
        EeScenarioCondition { kind, player: 9, other_player: 8, op: 2, ..EeScenarioCondition::default() }
    }

    #[test]
    fn attribute_conditions_compare_against_the_amount_or_other_players() {
        let mut w = world();
        w.values.insert(ScenarioRead::Resource(3, 4), 30);
        w.exists[3] = true;
        let mut c = condition(EE_SCENARIO_CONDITION_PLAYER_ATTRIBUTE);
        c.player = 9; // player 3
        c.attribute = 2;
        c.amount = 30;
        assert!(evaluate(&mut w, &c));
        c.amount = 31;
        assert!(!evaluate(&mut w, &c));
        // against player 2's stone, every other of a group (all computers: 2 and 3)
        c.uses_player_attribute = true;
        c.other_player = 4;
        c.other_attribute = 2;
        c.op = 4; // >
        w.values.insert(ScenarioRead::Resource(2, 4), 20);
        assert!(evaluate(&mut w, &c));
        w.values.insert(ScenarioRead::Resource(2, 4), 40);
        assert!(!evaluate(&mut w, &c));
    }

    #[test]
    fn group_conditions_need_any_player_and_a_random_one_every_player() {
        let mut w = world();
        w.exists[3] = true;
        let mut c = condition(EE_SCENARIO_CONDITION_PLAYER_DIPLOMACY);
        c.player = 4; // every computer: a group (the choice -1), so any of them
        c.other_player = 7; // player 1
        c.diplomacy = 1;
        assert!(!evaluate(&mut w, &c));
        w.values.insert(ScenarioRead::Enemy(3, 1), 1);
        assert!(evaluate(&mut w, &c));
        // a random player with nature, not single: one chosen, so every listed player must hold
        c.player = 5;
        w.draws = vec![3];
        assert!(!evaluate(&mut w, &c));
        for p in 0..3 {
            w.values.insert(ScenarioRead::Enemy(p, 1), 1);
        }
        w.draws = vec![1];
        assert!(evaluate(&mut w, &c));
        assert!(w.draws.is_empty());
    }

    #[test]
    fn technology_conditions_take_epochs_then_nodes() {
        let mut w = world();
        let mut c = condition(EE_SCENARIO_CONDITION_PLAYER_TECHNOLOGY);
        c.player = 7;
        w.values.insert(ScenarioRead::EpochCount, 15);
        w.values.insert(ScenarioRead::Epoch(1), 4);
        c.technology = 4;
        assert!(evaluate(&mut w, &c));
        c.technology = 5;
        assert!(!evaluate(&mut w, &c));
        c.technology = 100;
        assert!(!evaluate(&mut w, &c));
        w.available = true;
        assert!(evaluate(&mut w, &c));
    }

    #[test]
    fn game_attributes_chain_time_hour_and_difficulty() {
        let mut w = world();
        let mut c = condition(EE_SCENARIO_CONDITION_GAME_ATTRIBUTE);
        assert!(!evaluate(&mut w, &c));
        c.uses_elapsed_time = true;
        c.min_time = 10;
        c.max_time = 20;
        w.time_ms = 15000.0;
        assert!(evaluate(&mut w, &c));
        w.time_ms = 25000.0;
        assert!(!evaluate(&mut w, &c));
        c.uses_elapsed_time = false;
        c.uses_hour = true;
        // time of day 0.25: (long)(-6.0) = -6; (30 + 6) % 24 = 12
        w.day = 0.25;
        c.hour = 12;
        assert!(evaluate(&mut w, &c));
        c.hour = 13;
        assert!(!evaluate(&mut w, &c));
        c.hour = 0;
        c.uses_difficulty = true;
        c.difficulty = 2;
        w.values.insert(ScenarioRead::Difficulty, 2);
        assert!(evaluate(&mut w, &c));
        w.values.insert(ScenarioRead::Difficulty, 1);
        assert!(!evaluate(&mut w, &c));
    }

    #[test]
    fn trigger_attributes_test_fired_then_on() {
        let mut w = world();
        let mut c = condition(EE_SCENARIO_CONDITION_TRIGGER_ATTRIBUTE);
        c.trigger = 3;
        assert!(evaluate(&mut w, &c));
        c.has_trigger_fired = true;
        w.trigger = Some(TriggerState { fired: true, on: false });
        assert!(evaluate(&mut w, &c));
        c.is_trigger_on = true;
        assert!(!evaluate(&mut w, &c));
        w.trigger = Some(TriggerState { fired: true, on: true });
        assert!(evaluate(&mut w, &c));
        w.trigger = None;
        c.is_trigger_on = false;
        assert!(!evaluate(&mut w, &c));
    }
}
