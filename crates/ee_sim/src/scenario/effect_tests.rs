//! effect.rs, effect_ai.rs and task.rs over a world that logs its calls.

use crate::scenario::effect_trace::Trace;
use crate::scenario::host::ScenarioRead;
use crate::scenario::placement::TileQuery;
use std::collections::BTreeMap;

use super::*;
use crate::scenario::effect_ai;
use crate::scenario::fields::{effect_defaults, EeScenarioObjectFields};

#[derive(Clone, Default)]
struct Unit {
    player: i64,
    hp: i64,
    x: i64,
    y: i64,
    ty: i64,
    category: i64,
    complex: bool,
    command: i64,
    commandable: bool,
    container: i64,
    wall: bool,
}

fn living(player: i64, x: i64, y: i64) -> Unit {
    Unit {
        player,
        hp: 10,
        x,
        y,
        complex: true,
        commandable: true,
        container: -1,
        command: EE_SCENARIO_K_ACTION_IDLE,
        ..Default::default()
    }
}

#[derive(Default)]
struct World {
    log: Vec<String>,
    units: BTreeMap<i64, Unit>,
    objects: BTreeMap<i32, (EeScenarioObjectFields, Vec<i64>)>,
    players: i32,
    current: i64,
    draws: Vec<i64>,
    answers: BTreeMap<Trace, i64>,
    tiles: Vec<(i32, i32)>,
    occupants: BTreeMap<(i32, i32), Vec<u64>>,
    refused_once: Option<u64>,
    group: Vec<i64>,
}

impl World {
    fn new(players: i32) -> World {
        World { players, current: 1, ..Default::default() }
    }
    fn object(mut self, index: i32, units: &[i64]) -> World {
        self.objects.insert(index, (EeScenarioObjectFields::default(), units.to_vec()));
        self
    }
    fn unit(mut self, id: i64, u: Unit) -> World {
        self.units.insert(id, u);
        self
    }
    fn calls(&self) -> Vec<&str> {
        self.log.iter().map(|s| s.as_str()).collect()
    }
}

impl Host for World {
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        self.occupants.get(&(x, y)).cloned().unwrap_or_default()
    }

    fn read(&mut self, op: ScenarioRead) -> i64 {
        match op {
            ScenarioRead::NumPlayers => self.players as i64,
            ScenarioRead::PlayerExists(a) => (0..self.players).contains(&a) as i64,
            ScenarioRead::PlayerHuman(a) => (a == 1) as i64,
            ScenarioRead::PlayerComputer(a) => (a >= 2) as i64,
            ScenarioRead::PlayerId(a) => a as i64,
            ScenarioRead::Enemy(a, b) => (a != b) as i64,
            ScenarioRead::CaptureSeed => -1,
            ScenarioRead::ClassSelectable(a) => (a != 99) as i64,
            ScenarioRead::ObjectExists(a) => self.objects.contains_key(&a) as i64,
            ScenarioRead::MapTileExists(a, _b) => (a >= 0) as i64,
            ScenarioRead::Random(a, b) => {
                self.log.push(format!("random {a} {b}"));
                if self.draws.is_empty() {
                    a as i64
                } else {
                    self.draws.remove(0)
                }
            }
            ScenarioRead::ObjectUnitCount(a) => self.objects[&a].1.len() as i64,
            ScenarioRead::ObjectUnitAt(a, b) => self.objects[&a].1[b as usize],
            _ => panic!("read {op:?}"),
        }
    }
    fn tiles(&mut self, op: TileQuery) -> Vec<(i32, i32)> {
        let TileQuery::Area(a) = op else { panic!("expected area tiles") };
        self.log.push(format!("tiles {a}"));
        self.tiles.clone()
    }
    fn change_player(&mut self, player: i32, change: crate::scenario::player::PlayerChange) {
        self.log.push(format!("player {player} {change:?}"));
    }
    fn object(&mut self, index: i32) -> Option<EeScenarioObjectFields> {
        self.objects.get(&index).map(|o| o.0)
    }
    fn load_graphic(&mut self, index: u32) -> Option<(usize, GraphicKind)> {
        self.log.push(format!("load {index}"));
        (index != 0).then_some((43, GraphicKind::Weather))
    }
    fn weather(&mut self, graphic: usize, tiles: &[[i32; 2]]) {
        self.log.push(format!("weather {graphic} {tiles:?}"));
    }
    fn unload_graphic(&mut self, graphic: usize) {
        self.log.push(format!("unload {graphic}"));
    }
    fn area_state(&mut self, index: u32) -> Option<(bool, bool)> {
        self.log.push(if index == 0 { "6".into() } else { format!("6 {index}") });
        Some((false, false))
    }
    fn effect_unit(&mut self, id: u32) -> Option<EffectUnit> {
        let u = self.units.get(&i64::from(id))?;
        Some(EffectUnit {
            id,
            complex_handle: if u.complex { 2 } else { 0 },
            hit_points: u.hp as i32,
            tile: (u.x as i32, u.y as i32),
            on_tile: u.x != -10000,
            player: u.player as i32,
            player_index: u.player as i32,
            unit_type: u.ty as i32,
            category: u.category as u32,
            command: u.command as u32,
            commandable: u.commandable,
            container: u32::try_from(u.container).ok(),
            wall: u.wall,
            ..Default::default()
        })
    }
    fn record(&mut self, op: Trace, a: &[i64]) -> i64 {
        match op {
            Trace::CurrentPlayer => return self.current,
            Trace::ObjectEvaluate => {
                self.log.push(format!("evaluate {}", a[0]));
                return self.objects.contains_key(&(a[0] as i32)) as i64;
            }
            Trace::GroupNew => self.group.clear(),
            Trace::GroupAdd | Trace::GroupAddTasked => self.group.push(a[0]),
            Trace::GroupCount => return self.group.len() as i64,
            Trace::GroupUnit => return self.group[a[0] as usize],
            Trace::GroupFirst => return self.group.first().copied().unwrap_or(-1),
            _ => {}
        }
        let args: Vec<String> = a.iter().rev().skip_while(|&&v| v == 0).map(|v| v.to_string()).collect();
        let args: Vec<String> = args.into_iter().rev().collect();
        self.log.push(format!("{op} {}", args.join(" ")).trim_end().to_string());
        if op == Trace::CalTryUnit && self.refused_once == Some(a[1] as u64) {
            self.refused_once = None;
            return 0;
        }
        self.answers.get(&op).copied().unwrap_or(0)
    }
}

fn effect(ty: u32) -> EeScenarioEffectFields {
    let mut e = effect_defaults();
    e.mType = ty;
    e
}

/// The log's world calls of `op` (as "op args").
fn of(w: &World, op: Trace) -> Vec<String> {
    let prefix = format!("{op}");
    w.log.iter().filter(|l| l.split(' ').next() == Some(&prefix)).cloned().collect()
}

#[test]
fn victory_ends_the_chosen_players_game_and_stops_their_ai() {
    let mut w = World::new(4);
    w.answers.insert(Trace::PlayerObserver, 0);
    let mut e = effect(2);
    e.mPlayerAction = 0;
    e.mPlayer = 4; // every computer player
    execute(&mut w, &e, false);
    let r = Trace::PlayerResult;
    let a = Trace::ComputerSetActive;
    assert_eq!(of(&w, r), vec![format!("{r} 2 1"), format!("{r} 3 1")]);
    assert_eq!(of(&w, a), vec![format!("{a} 2"), format!("{a} 3")]);
}

#[test]
fn a_military_target_is_stored_for_the_computers_and_removed_by_its_off() {
    effect_ai::clear_targets();
    let mut w = World::new(4).object(5, &[7]).unit(7, living(2, 12, 34));
    let mut e = effect(6);
    e.mAIAction = 0; // Modify AI Military Target
    e.mPlayer = 4; // every computer player: 2 and 3
    e.mTargetObject = 5;
    e.mIsAttack = true;
    e.mIsAddTarget = true;
    execute(&mut w, &e, false);
    assert_eq!(effect_ai::ai_targets(2), vec![(12, 34, true)]);
    assert_eq!(effect_ai::ai_targets(3), vec![(12, 34, true)]);
    // the same effect as an "off" takes it back
    e.mIsAddTarget = false;
    execute(&mut w, &e, false);
    assert!(effect_ai::ai_targets(2).is_empty());
    assert!(effect_ai::ai_targets(3).is_empty());
    effect_ai::clear_targets();
}

#[test]
fn a_defend_target_is_stored_apart_from_an_attack_target() {
    effect_ai::clear_targets();
    let mut w = World::new(4).object(5, &[7]).unit(7, living(2, 12, 34));
    let mut e = effect(6);
    e.mAIAction = 0; // Modify AI Military Target
    e.mPlayer = 4; // every computer player
    e.mTargetObject = 5;
    e.mIsAttack = true;
    e.mIsAddTarget = true;
    execute(&mut w, &e, false);
    assert_eq!(effect_ai::ai_targets(2), vec![(12, 34, true)]);
    // the same tile on the defend list is an entry of its own
    e.mIsAttack = false;
    execute(&mut w, &e, false);
    assert_eq!(effect_ai::ai_targets(2), vec![(12, 34, true), (12, 34, false)]);
    // the defend entry's off takes only it back
    e.mIsAddTarget = false;
    execute(&mut w, &e, false);
    assert_eq!(effect_ai::ai_targets(2), vec![(12, 34, true)]);
    effect_ai::clear_targets();
}

#[test]
fn the_test_seam_adds_a_target_once() {
    // --scen-target's store call (upstream scentarget's add): no duplicate, and the lists stay separate
    effect_ai::clear_targets();
    effect_ai::add_target(3, 8, 9, false);
    effect_ai::add_target(3, 8, 9, false);
    effect_ai::add_target(3, 8, 9, true);
    assert_eq!(effect_ai::ai_targets(3), vec![(8, 9, false), (8, 9, true)]);
    assert!(effect_ai::ai_targets(2).is_empty());
    effect_ai::clear_targets();
}

#[test]
fn diplomacy_skips_the_player_itself_and_notices_only_enemies() {
    let mut w = World::new(4);
    let mut e = effect(2);
    e.mPlayerAction = 3;
    e.mPlayer = 8; // player 2
    e.mDiplomacyPlayer = 4; // every computer player: 2 and 3
    e.mDiplomacy = 0;
    execute(&mut w, &e, false);
    let s = Trace::SetStance;
    let n = Trace::NoticeTarget;
    assert_eq!(of(&w, s), vec![format!("{s} 2 3")]);
    assert_eq!(of(&w, n), vec![format!("{n} 2 3")]);
}

#[test]
fn trigger_states_write_the_trigger() {
    for (state, want) in
        [(0, vec!["54 9", "54 9 1 1"]), (1, vec!["54 9 1"]), (2, vec!["54 9 2 1"]), (3, vec!["54 9 2"])]
    {
        let mut w = World::new(2);
        let mut e = effect(3);
        e.mTrigger = 9;
        e.mTriggerState = state;
        execute(&mut w, &e, false);
        assert_eq!(w.calls(), want);
    }
}

#[test]
fn daylight_hour_and_cinematic_speed_as_the_original_rounds_them() {
    let mut w = World::new(2);
    let mut e = effect(5);
    e.mGameAction = 0;
    e.mDaylightHour = 9;
    execute(&mut w, &e, false);
    let want = (3.0f32 * (1.0f32 / 24.0)).to_bits();
    assert_eq!(w.calls(), vec![format!("62 {want}")]);
    let mut w = World::new(2);
    e.mGameAction = 4;
    e.mDaylightHour = 7;
    execute(&mut w, &e, false);
    let speed = 7.0f32 * 0.1f32 + 0.1f32;
    assert_eq!(w.calls(), vec!["77".to_string(), format!("78 {}", speed.to_bits())]);
}

#[test]
fn end_cinematic_waits_for_the_dialogue() {
    let mut w = World::new(2);
    let mut e = effect(5);
    e.mGameAction = 5;
    execute(&mut w, &e, false);
    assert_eq!(w.calls(), vec!["9", "80"]);
    let mut w = World::new(2);
    w.answers.insert(Trace::DialogIdle, 1);
    execute(&mut w, &e, false);
    assert_eq!(w.calls(), vec!["9", "79"]);
}

#[test]
fn kill_takes_only_living_units_and_evaluates_a_dynamic_object() {
    let mut w =
        World::new(2).object(3, &[10, 11, 12]).unit(10, living(1, 0, 0)).unit(11, Unit { hp: 0, ..living(1, 0, 0) });
    w.objects.get_mut(&3).unwrap().0.mIsDynamic = true;
    let mut e = effect(1);
    e.mObjectAction = 3;
    e.mObject = 3;
    execute(&mut w, &e, false);
    assert_eq!(w.calls(), vec!["evaluate 3", "21 10 1"]);
}

#[test]
fn freeze_circles_aircraft_closes_gates_and_leaves_walls() {
    let mut wall = living(1, 0, 0);
    wall.wall = true;
    let mut w = World::new(2)
        .object(0, &[1, 2, 3])
        .unit(1, Unit { category: EE_SCENARIO_K_CATEGORY_AIRPLANE, command: 1000, ..living(1, 0, 0) })
        .unit(2, Unit { category: EE_SCENARIO_K_CATEGORY_GATE, ..living(1, 0, 0) })
        .unit(3, wall);
    let mut e = effect(1);
    e.mObjectAction = 1;
    execute(&mut w, &e, false);
    let actions = of(&w, Trace::Action);
    assert_eq!(
        actions,
        vec![format!("24 1 {EE_SCENARIO_K_ACTION_CIRCLE}"), format!("24 2 {EE_SCENARIO_K_ACTION_CLOSING}")]
    );
    assert_eq!(of(&w, Trace::SetDisabled), vec!["26 1 1", "26 2 1", "26 3 1"]);
    assert_eq!(of(&w, Trace::SetCommandable), vec!["27 1", "27 2", "27 3"]);
}

#[test]
fn owner_converts_farms_last_and_the_newest_first() {
    let farm = |id| Unit { ty: EE_SCENARIO_K_TYPE_FARM, ..living(1, id, 0) };
    let mut w = World::new(4)
        .object(0, &[5, 9, 7, 8])
        .unit(5, farm(5))
        .unit(9, farm(9))
        .unit(7, living(1, 0, 0))
        .unit(8, living(1, 0, 0));
    let mut e = effect(1);
    e.mObjectAction = 9;
    e.mNewOwner = 8; // player 2
    execute(&mut w, &e, false);
    let c = Trace::Convert;
    assert_eq!(of(&w, c), vec![format!("{c} 8 2"), format!("{c} 7 2"), format!("{c} 9 2"), format!("{c} 5 2")]);
}

#[test]
fn unit_attribute_distinguishes_absent_and_high_bit_ids() {
    let mut w = World::new(2);
    let mut e = effect(1);
    e.mObjectAction = 12;
    e.mAttribute = 3;
    e.mUsesPercent = true;
    e.mAttributeAmount = (-7i32) as u32;
    e.mAttributeMode = 2;
    e.mAttributeUnit = u32::MAX;
    change_attribute(&mut w, &e);
    e.mAttributeUnit = 0x80000001;
    change_attribute(&mut w, &e);
    let action = Trace::ChangeUnit;
    assert_eq!(of(&w, action), [format!("{action} -1 3 1 -7 2"), format!("{action} 2147483649 3 1 -7 2")]);
}

#[test]
fn class_attributes_go_once_to_each_type_and_player() {
    let mut w = World::new(4)
        .object(0, &[1, 2, 3])
        .unit(1, Unit { ty: 40, ..living(2, 0, 0) })
        .unit(2, Unit { ty: 40, ..living(2, 0, 0) })
        .unit(3, Unit { ty: 41, ..living(3, 0, 0) });
    w.objects.get_mut(&0).unwrap().0.mNearCheck = 1;
    let mut e = effect(1);
    e.mObjectAction = 12;
    e.mAttribute = 25;
    e.mAttributeAmount = 5;
    w.answers.insert(Trace::CaModify, 1);
    execute(&mut w, &e, false);
    let m = Trace::CaPending;
    assert_eq!(of(&w, m), vec![format!("{m} 2 40 25 0 5"), format!("{m} 3 41 25 0 5")]);
}

#[test]
fn weather_uses_area_order_and_releases_the_loaded_effect_after_creation() {
    let mut w = World::new(2);
    w.tiles = vec![(7, 4), (1, 9), (7, 4)];
    let mut e = effect(5);
    e.mGameAction = 3;
    e.mPlacedEffect = 4;
    e.mUsesPlaceArea = true;
    e.mPlaceArea = 6;
    execute(&mut w, &e, false);
    assert_eq!(w.calls(), ["load 4", "6 6", "tiles 6", "weather 43 [[7, 4], [1, 9], [7, 4]]", "unload 43"]);
    w.log.clear();
    e.mPlacedEffect = 0;
    execute(&mut w, &e, false);
    assert_eq!(w.calls(), ["load 0"]);
    assert_eq!(GraphicKind::from_id(0x21), GraphicKind::Pair);
    assert_eq!(GraphicKind::from_id(0x2d), GraphicKind::Marching);
}

#[test]
fn area_calamity_preserves_tile_order_and_retries_only_refused_casts() {
    let mut w = World::new(2);
    w.tiles = vec![(1, 1), (2, 1), (3, 1)];
    w.occupants.insert((1, 1), vec![21, 0, 19]);
    w.occupants.insert((2, 1), vec![19, 21, 9]);
    w.occupants.insert((3, 1), vec![19, 9]);
    w.refused_once = Some(19);
    w.answers.insert(Trace::CalClass, 1);
    w.answers.insert(Trace::CalType, 3);
    w.answers.insert(Trace::CalTryUnit, 1);
    let mut e = effect(5);
    e.mGameAction = 2;
    e.mPlacedEffect = 4;
    e.mUsesPlaceArea = true;
    e.mPlaceArea = 6;
    execute(&mut w, &e, false);
    assert_eq!(of(&w, Trace::CalTryUnit), ["70 4 21", "70 4 19", "70 4 19", "70 4 9"]);
}

#[test]
fn a_location_calamity_strikes_the_first_shuffled_tile() {
    let mut w = World::new(2);
    w.tiles = vec![(1, 1), (2, 2), (3, 3)];
    w.draws = vec![0, 2]; // the shuffle: (2,2) to the front, then (3,3) stays
    w.answers.insert(Trace::CalClass, 1);
    w.answers.insert(Trace::CalType, 2);
    w.answers.insert(Trace::CalCanCast, 1);
    let mut e = effect(5);
    e.mGameAction = 2;
    e.mPlacedEffect = 4;
    e.mUsesPlaceArea = true;
    e.mPlaceArea = 6;
    execute(&mut w, &e, false);
    assert_eq!(of(&w, Trace::CalLocation), vec!["68 4 2 2"]);
}

#[test]
fn task_object_deals_units_round_robin_and_moves_each_player_group() {
    // three sources of players 2, 2, 3 and two targets of players 2 and 3 (ENEMY: any other player)
    let mut w = World::new(4)
        .object(0, &[1, 2, 3])
        .object(1, &[20, 21])
        .unit(1, living(2, 0, 0))
        .unit(2, living(2, 0, 0))
        .unit(3, living(3, 0, 0))
        .unit(20, living(2, 5, 6))
        .unit(21, living(3, 7, 8));
    let mut e = effect(1);
    e.mObjectAction = 5;
    e.mTaskObject = 1;
    e.mTaskAction = 0;
    execute(&mut w, &e, false);
    // target 20 takes sources 1 and 3 (players 2 and 3), target 21 takes source 2 (player 2)
    assert_eq!(of(&w, Trace::GroupNew), vec!["141 2", "141 3", "141 2"]);
    // another player's target is attacked, an own unit moved to
    assert_eq!(of(&w, Trace::GroupAttack), vec!["150 20", "150 21"]);
    let (x5, y6) = (5.0f32.to_bits(), 6.0f32.to_bits());
    assert_eq!(of(&w, Trace::GroupMove), vec![format!("174 {x5} {y6} 1")]);
}

#[test]
fn task_area_places_off_map_units_and_groups_the_rest() {
    let mut w = World::new(4).object(0, &[1, 2]).unit(1, living(2, 4, 4)).unit(2, living(2, -10000, -10000));
    w.tiles = vec![(9, 9), (10, 11)];
    w.draws = vec![1];
    let mut e = effect(1);
    e.mObjectAction = 6;
    e.mTaskArea = 2;
    e.mTaskAction = 1;
    execute(&mut w, &e, false);
    let (x, y) = (10.0f32.to_bits(), 11.0f32.to_bits());
    assert_eq!(of(&w, Trace::AreaLocation), vec![format!("184 {x} {y}")]);
    assert_eq!(of(&w, Trace::AreaPlace), vec!["181 2"]);
    assert_eq!(of(&w, Trace::GroupPatrolTo), vec![format!("171 2 {x} {y} 1")]);
    assert_eq!(w.log.last().unwrap(), "183");
}

#[test]
fn task_area_with_no_tiles_does_nothing_more() {
    let mut w = World::new(4).object(0, &[1]).unit(1, living(2, 4, 4));
    let mut e = effect(1);
    e.mObjectAction = 6;
    execute(&mut w, &e, false);
    assert_eq!(w.calls(), vec!["6", "tiles 0"]);
}

#[test]
fn the_ai_group_and_build_effects_do_nothing() {
    // main's stage 5 deleted the C++ attack groups these effects raised; action 0 (the military target) is kept
    // (a_military_target_is_stored_for_the_computers_and_removed_by_its_off), 1 and 2 still do nothing
    for action in 1..3 {
        let mut w = World::new(4).object(5, &[30]).unit(30, living(1, 3, 3));
        let mut e = effect(6);
        e.mAIAction = action;
        e.mPlayer = 4;
        e.mTargetObject = 5;
        execute(&mut w, &e, false);
        assert!(w.calls().is_empty(), "action {action}: {:?}", w.calls());
    }
}

#[test]
fn script_camera_follows_camera_objects() {
    let cam = |x| Unit { ty: EE_SCENARIO_K_TYPE_CAMERA_OBJECT, ..living(0, x, 0) };
    let mut w = World::new(2).object(4, &[1, 2]).unit(1, cam(1)).unit(2, cam(2));
    w.current = 1;
    let mut e = effect(2);
    e.mPlayerAction = 1;
    e.mPlayer = 7; // player 1
    e.mTargetObject = 4;
    e.mLocationObject = 4;
    e.mIntValue1 = 500;
    e.mIntValue2 = 3;
    e.mUsesTargetArea = false;
    e.mUsesLocationArea = false;
    execute(&mut w, &e, false);
    // (zoom 3: level 2 * 0.02 - 1 is below 0, so the zoom's argument is 0)
    let keys = of(&w, Trace::CameraKey);
    assert_eq!(keys, vec!["89 1".to_string(), "89 2 500".to_string()]);
    assert_eq!(of(&w, Trace::CameraZoom), vec!["88"]);
    assert_eq!(w.log.last().unwrap(), "90");
}

#[test]
fn script_camera_moves_between_units_without_camera_objects() {
    let mut w = World::new(2).object(4, &[1]).object(5, &[2]).unit(1, living(1, 0, 0)).unit(2, living(1, 0, 0));
    let mut e = effect(2);
    e.mPlayerAction = 1;
    e.mPlayer = 7;
    e.mTargetObject = 4;
    e.mLocationObject = 5;
    e.mIntValue1 = 100;
    e.mUsesTargetArea = false;
    e.mUsesLocationArea = false;
    execute(&mut w, &e, false);
    let level = (-1.1f32).to_bits();
    assert_eq!(of(&w, Trace::CameraMove), vec![format!("93 2 1 0 100 {level}")]);
}

#[test]
fn set_ai_variable_stores_on_computers_and_defers_per_player() {
    let mut w = World::new(4);
    let mut e = effect(6);
    e.mAIAction = 5;
    e.mPlayer = 4;
    e.mAIAttribute = 0;
    execute(&mut w, &e, false);
    let stores = of(&w, Trace::AiStore);
    let mut writes = Vec::new();
    let deferred = crate::scenario::aivar::ai_variable(&e, &mut writes);
    assert_eq!(stores.len(), writes.len() * 2);
    assert_eq!(of(&w, Trace::AddPendingPlayer).len(), if deferred { 2 } else { 0 });
}

#[test]
fn dialogue_goes_to_the_current_player_and_an_empty_box_to_the_others() {
    let mut w = World::new(4);
    w.current = 2;
    let mut e = effect(4);
    e.mMediaAction = 2;
    e.mMessagePlayer = 4;
    execute(&mut w, &e, true);
    assert_eq!(w.calls(), vec!["57", "58 1", "59"]);
}
