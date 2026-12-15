use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    TechLoad,
    ContinentId,
    TownContinent,
    TownClosest,
    GoalQueues,
    ClearGoalQueue,
    NextUnit,
    FinishLoad,
    ClassCount,
    ClassStats,
    StatsMediaCount,
    ButtonLoads,
    StatsLoadMedia,
    StatsType,
    ClassUnloadMedia,
    Detached,
    SetDetached,
    Goals0Size,
    BuildQueueSize,
    ActiveGroup,
    GroupRemove,
    TownPatrol,
    TownSetPatrol,
    TownRefresh,
    GameTime,
    Cloaked,
    SetCloaked,
    RemoveFromTile,
    RemoveFromRegion,
    InfluenceRemove,
    IsLocal,
    IsHuman,
    NoHumanDefeat,
    NoDefeatHit,
    SetManagerContains,
    Waypoints,
    NextWaypoint,
    PathStart,
    TileEmpty,
    MeshValid,
    DropPath,
    StartIdle,
    ActionChanged,
    ShareRemove,
    TechResetRange,
    TechApplySaved,
    UnloadClassMedia,
    AtcUpdate,
    KillKilled,
}
use Call::*;

use crate::units::player_lists::{apply_vec, PlayerList};

/// Model game state separately from the trace. Queries read typed values, including
/// full-width handles, regardless of the representation used to log their arguments.
#[derive(Default)]
struct World {
    towns: Vec<u64>,
    closest: Vec<(u64, (i32, i32))>,
    hull: Vec<(i32, i32)>,
    registered: Vec<u64>,
    herds: Vec<u64>,
    allies: Vec<u64>,
    patrols: Vec<u64>,
    wonders: Vec<u64>,
    results: Vec<(Vec<u8>, Vec<u8>)>,
    warnings: Vec<std::ffi::CString>,
    saved: Option<Box<EeUnitsPlayerSaved>>,

    continent: u16,
    town_continents: Vec<(u64, u16)>,
    units: Vec<u64>,
    goal_queues: u32,
    detached: bool,
    goals: usize,
    active_group: u64,
    stats: Vec<u64>,
    media: Vec<(u64, i32, u64)>,
    town_patrols: Vec<(u64, u64)>,
    game_time: u32,
    wonder_start: u32,
    local: bool,
    prevent_defeat: bool,
    waypoint_unit: Option<u64>,
    valid_mesh_x: Option<i32>,
    tiles_empty: bool,
    tech_load_result: i32,

    calls: Vec<(Call, u64, i64, i64)>,
    list: Vec<u64>,
    refs: Vec<(char, u64)>,
    complex: bool,
    on_tile: bool,
    points: Vec<u64>,
    moves: Vec<(u64, [f32; 3])>,
    rect_units: Vec<u64>,
    ring: Vec<[i32; 2]>,
}

impl World {
    fn observe(&mut self, op: Call, a: u64, b: i64, c: i64) {
        self.calls.push((op, a, b, c));
    }
    fn ops(&self) -> Vec<Call> {
        self.calls.iter().map(|c| c.0).collect()
    }
}

impl RestHost for World {
    fn register_area(&mut self, area: u64) {
        self.registered.push(area);
    }
    fn rts_checksum(&mut self, _: u64, out: &mut EeErrorChecksum) {
        out.add(b"RTSPlayer", 1);
    }
    fn tech_checksum(&mut self, _: u64) -> u32 {
        2
    }
    fn save_tree(&mut self, _: u64, file: &mut EeFsMemFileObj) {
        assert_eq!(ee_base::fs::CppFile(std::ptr::from_mut(file).cast()).write_i32(0x4321), 0);
    }
    fn load_tree(&mut self, _: u64, file: &mut EeFsMemFileObj) -> i32 {
        let mut marker = 0;
        assert_eq!(ee_base::fs::CppFile(std::ptr::from_mut(file).cast()).read_i32(&mut marker), 0);
        assert_eq!(marker, 0x4321);
        self.observe(TechLoad, 0, 0, 0);
        self.tech_load_result
    }
    fn continent_id(&mut self, x: i32, y: i32) -> u16 {
        self.observe(ContinentId, 0, x as i64, y as i64);
        self.continent
    }
    fn nearest_town(&mut self, player: u64, (x, y): (i32, i32), continent: Option<u16>) -> u64 {
        closest_in_order((x, y), &self.towns(player), |town| {
            if let Some(expected) = continent {
                self.observe(TownContinent, town, 0, 0);
                if self.town_continents.iter().find(|v| v.0 == town).map_or(0, |v| v.1) != expected {
                    return None;
                }
            }
            self.calls.push((TownClosest, town, x as i64, y as i64));
            Some(self.closest.iter().find(|(id, _)| *id == town).unwrap().1)
        })
    }
    fn goal_queues(&mut self, unit: u64) -> u32 {
        self.observe(GoalQueues, unit, 0, 0);
        self.goal_queues
    }
    fn clear_goal_queue(&mut self, unit: u64, queue: u32) {
        self.observe(ClearGoalQueue, unit, queue as i64, 0);
    }
    fn next_unit(&mut self, _: u64, previous: u64) -> u64 {
        self.observe(NextUnit, previous, 0, 0);
        let i = if previous == 0 { 0 } else { self.units.iter().position(|u| *u == previous).unwrap() + 1 };
        self.units.get(i).copied().unwrap_or_default()
    }
    fn finish_load(&mut self, unit: u64, (major, minor): (i32, i32)) {
        self.observe(FinishLoad, unit, major as i64, minor as i64);
    }
    fn loaded_media(&mut self, _: u64, start: usize) -> Option<LoadedClass> {
        for i in start..self.stats.len() {
            self.observe(ClassCount, 0, 0, 0);
            self.observe(ClassStats, 0, i as i64, 0);
            let stats = self.stats[i];
            if stats != 0 {
                self.observe(StatsMediaCount, stats, 0, 0);
                if self.media.iter().any(|v| v.0 == stats && v.1 != 0) {
                    return Some(LoadedClass { index: i, stats, class: stats });
                }
            }
        }
        self.observe(ClassCount, 0, 0, 0);
        None
    }
    fn missing_media(&mut self, p: u64, class: i32, buttons: bool) -> Option<Vec<u8>> {
        self.observe(ClassStats, 0, class as i64, 0);
        let stats = *self.stats.get(class as u32 as usize)?;
        if stats == 0 {
            return None;
        }
        self.observe(if buttons { ButtonLoads } else { StatsMediaCount }, stats, 0, 0);
        (buttons || !self.media.iter().any(|v| v.0 == stats && v.1 != 0))
            .then(|| media_warning(b"Archer", buttons, self.player_id(p)))
    }
    fn load_media(&mut self, player: u64, media: LoadedClass) {
        self.observe(StatsLoadMedia, media.class, 0, 0);
        self.observe(StatsType, media.stats, 0, 0);
        let kind = self.media.iter().find(|v| v.0 == media.stats).map_or(0, |v| v.2);
        self.list_add(player, PlayerList::SoundClasses, kind);
    }
    fn unload_media(&mut self, index: usize) {
        self.observe(ClassUnloadMedia, 0, index as i64, 0);
    }
    fn finish_goal(&mut self, _: u64, unit: u64) -> GoalFinish {
        self.observe(Detached, unit, 0, 0);
        if self.detached {
            self.observe(SetDetached, unit, 0, 0);
        }
        self.observe(Goals0Size, unit, 0, 0);
        if self.goals > 1 {
            return GoalFinish::Done;
        }
        self.observe(BuildQueueSize, unit, 0, 0);
        self.observe(ActiveGroup, unit, 0, 0);
        if self.active_group == 0 {
            GoalFinish::Done
        } else {
            GoalFinish::Leave(self.active_group)
        }
    }
    fn group_remove(&mut self, group: u64, unit: u64) {
        self.observe(GroupRemove, group, unit as i64, 0);
    }
    fn unpatrolled_town(&mut self, player: u64, index: usize) -> Option<u64> {
        let town = self.list_at(player, PlayerList::Towns, index);
        if town == 0 {
            return None;
        }
        self.observe(TownPatrol, town, 0, 0);
        (!self.town_patrols.iter().any(|&(t, g)| t == town && g != 0)).then_some(town)
    }
    fn can_adopt_patrol(&mut self, player: u64, candidate: PatrolCandidate) -> bool {
        let group = candidate.group;
        let owned = self.towns(player).into_iter().filter(|&town| town != 0).any(|town| {
            self.observe(TownPatrol, town, 0, 0);
            self.town_patrols.contains(&(town, group))
        });
        !owned
            && self.points.clone().into_iter().any(|u| {
                let tile = self.tile(u);
                self.hull.contains(&tile)
            })
    }
    fn set_town_patrol(&mut self, town: u64, group: u64) {
        self.observe(TownSetPatrol, town, group as i64, 0);
    }
    fn refresh_town(&mut self, town: u64) {
        self.observe(TownRefresh, town, 0, 0);
    }
    fn change_wonders(&mut self, player: u64, change: WonderChange) {
        for wonder in self.list_all(player, PlayerList::Wonders) {
            let time = match change {
                WonderChange::Restart => {
                    self.observe(GameTime, 0, 0, 0);
                    self.game_time
                }
                WonderChange::Delay(amount) => self.wonder_start(wonder).wrapping_add(amount as u32),
            };
            self.observe(SetCloaked, wonder, time as i64, 0);
        }
    }
    fn wonder_start(&mut self, wonder: u64) -> u32 {
        self.observe(Cloaked, wonder, 0, 0);
        self.wonder_start
    }
    fn remove_from_tile(&mut self, unit: u64) {
        self.observe(RemoveFromTile, unit, 0, 0);
    }
    fn remove_from_region(&mut self, unit: u64) {
        self.observe(RemoveFromRegion, unit, 0, 0);
    }
    fn remove_influence(&mut self, unit: u64) {
        let (x, y) = self.tile(unit);
        self.observe(InfluenceRemove, unit, x as i64, y as i64);
    }
    fn is_local(&mut self, _: u64) -> bool {
        self.observe(IsLocal, 0, 0, 0);
        self.local
    }
    fn is_human(&mut self, _: u64) -> bool {
        self.observe(IsHuman, 0, 0, 0);
        false
    }
    fn no_human_defeat(&mut self) -> bool {
        self.observe(NoHumanDefeat, 0, 0, 0);
        self.prevent_defeat
    }
    fn note_prevented_defeat(&mut self) {
        self.observe(NoDefeatHit, 0, 0, 0);
    }
    fn has_waypoints(&mut self, unit: u64) -> bool {
        self.observe(Waypoints, unit, 0, 0);
        self.waypoint_unit == Some(unit)
    }
    fn advance_waypoint(&mut self, unit: u64) -> bool {
        self.observe(NextWaypoint, unit, 0, 0);
        true
    }
    fn path_start(&mut self, unit: u64) -> Option<[f32; 3]> {
        self.observe(PathStart, unit, 0, 0);
        Some([0.; 3])
    }
    fn free_tile(&mut self, _: u64, (x, y): (i32, i32)) -> Option<bool> {
        self.observe(TileEmpty, 0, x as i64, y as i64);
        if !self.tiles_empty || x == 9 {
            return None;
        }
        self.observe(MeshValid, 0, x as i64, y as i64);
        Some(self.valid_mesh_x == Some(x))
    }
    fn drop_path(&mut self, unit: u64) {
        self.observe(DropPath, unit, 0, 0);
    }
    fn start_idle(&mut self, unit: u64) {
        self.observe(StartIdle, unit, 0, 0);
    }
    fn action_changed(&mut self, unit: u64) {
        self.observe(ActionChanged, unit, 0, 0);
    }
    fn remove_shared_bonus(&mut self) {
        self.observe(ShareRemove, 0, 0, 0);
    }
    fn reset_epoch_range(&mut self, _: u64, (start, end): (i32, i32)) {
        self.observe(TechResetRange, 0, start as i64, end as i64);
    }
    fn apply_saved_tech(&mut self, _: u64, research: bool) {
        self.observe(TechApplySaved, 0, research as i64, 0);
    }
    fn unload_player_class(&mut self, _: u64, class: i32) {
        self.observe(UnloadClassMedia, 0, class as i64, 0);
    }
    fn update_air_control(&mut self, _: u64, index: usize) {
        self.observe(AtcUpdate, 0, index as i64, 0);
    }
    fn kill_herd_unit(&mut self, unit: u64, killed: bool) {
        self.observe(KillKilled, unit, killed as i64, 0);
    }
    fn list_op(&mut self, _: u64, list: PlayerList, op: ListOp) -> u64 {
        let l = match list {
            PlayerList::Towns => &mut self.towns,
            PlayerList::Herds => &mut self.herds,
            PlayerList::Allies => &mut self.allies,
            PlayerList::Patrols => &mut self.patrols,
            PlayerList::Wonders => &mut self.wonders,
            _ => &mut self.list,
        };
        apply_vec(l, list, op)
    }
    fn media_warning(&mut self, _: u64, text: Vec<u8>) {
        self.warnings.push(std::ffi::CString::from_vec_with_nul(text).unwrap());
    }
    fn with_saved_mut(&mut self, _: u64, f: &mut dyn FnMut(&mut EeUnitsPlayerSaved)) {
        let s = self.saved.get_or_insert_with(|| Box::new(EeUnitsPlayerSaved::default()));
        f(s);
    }
    fn is_complex(&mut self, _: u64) -> bool {
        self.complex
    }
    fn on_tile(&mut self, _: u64) -> bool {
        self.on_tile
    }
    fn tile(&mut self, _: u64) -> (i32, i32) {
        (3, 4)
    }
    fn influence(&mut self, _: u64) -> i32 {
        1
    }
    fn pg_reference(&mut self, g: u64) {
        self.refs.push(('+', g));
    }
    fn pg_dereference(&mut self, g: u64) {
        self.refs.push(('-', g));
    }
    fn footprint(&mut self, building: u64) -> Option<Footprint> {
        let (x, y) = self.tile(building);
        self.observe(SetManagerContains, 0, 5, SET_NO_FOOTPRINT);
        Some(Footprint { x, y, size: 2, recording: Default::default() })
    }
    fn complex_of(&mut self, u: u64) -> u64 {
        u
    }
    fn move_unit_to(&mut self, unit: u64, point: [f32; 3]) {
        self.moves.push((unit, point));
    }
    fn mesh_height(&mut self, x: f32, y: f32) -> f32 {
        x + y
    }
    fn location_z(&mut self, _: u64) -> f32 {
        1.0
    }
    fn units_in_rectangle(&mut self, _: &crate::app::capture::Recording, bounds: [f32; 4], units: &mut Vec<u64>) {
        self.refs.push(('r', bounds[2] as u64));
        units.extend_from_slice(&self.rect_units);
    }
    fn block_ring(&mut self, _: &Footprint, tiles: &mut Vec<[i32; 2]>) {
        self.refs.push(('b', 0));
        tiles.clone_from(&self.ring);
    }
    fn movable(&mut self, u: u64) -> bool {
        u != 0x66
    }
    fn tree_media(&mut self, _: u64) -> ((i32, i32), Vec<i32>) {
        ((2, 9), vec![31, 32])
    }
    fn reset_tech_tree(&mut self, _: u64) {
        self.refs.push(('t', 0));
    }
    fn refresh_upgrades(&mut self, _: u64) {
        self.refs.push(('u', 0));
    }
    fn player_id(&mut self, _: u64) -> u32 {
        3
    }
    fn unit_player(&mut self, u: u64) -> u64 {
        u & 0xff
    }
    type Chat = u64;
    fn chat_result(&mut self, player: u64, title: &[u8], line: &[u8]) {
        assert_eq!(player, 1);
        self.results.push((title.to_vec(), line.to_vec()));
    }
    fn names(&mut self, p: u64) -> (Vec<u8>, Vec<u8>, Self::Chat) {
        (b"Ann".to_vec(), b"Rome".to_vec(), p)
    }
}

#[test]
fn the_nearest_town_is_the_last_of_equals_from_the_end() {
    let mut w = World {
        towns: vec![10, 0, 11, 12],
        town_continents: vec![(11, 7)],
        closest: vec![(10, (2, 0)), (11, (0, -2)), (12, (5, 5))],
        ..Default::default()
    };
    // town 11 (distance 4) is found before town 10 (also 4): the strict compare keeps 11
    assert_eq!(nearest_area(&mut w, 1, 0, 0, false), 11);
    // on continent 7 only town 11
    w.continent = 7;
    assert_eq!(nearest_area(&mut w, 1, 0, 0, true), 11);
    assert_eq!(nearest_area(&mut World::default(), 1, 0, 0, false), 0);
}

#[test]
fn the_checksum_sums_the_resources_and_population_unsigned() {
    let mut w = World::default();
    let s = w.saved.get_or_insert_with(|| Box::new(EeUnitsPlayerSaved::default()));
    s.mResourceCaps = [1, 2, 3, 4, 5, 6, -1];
    s.mPopulationCount = 10;
    let mut checksum = EeErrorChecksum::new(true);
    super::checksum(&mut w, 1, &mut checksum);
    let entries = checksum.entries.iter().map(|e| (e.description.as_slice(), e.checksum)).collect::<Vec<_>>();
    assert_eq!(entries, [(b"RTSPlayer".as_slice(), 1), (b"EETechTree".as_slice(), 2), (b"EEPlayer".as_slice(), 30)]);
}

#[test]
fn herds_of_type_skip_unmatched_and_stale_entries_in_reverse_order() {
    use crate::units::player_lists::{matching_herds, EeUnitsPlayerLists};
    let mut world = crate::World::new();
    let mut player = crate::world::Player::new();
    let [first, other, last] = [3, 4, 3].map(|animal| {
        let (_, herd) = world.areas_mut().alloc_herd(0);
        world.areas_mut().herd_fields_mut(herd).unwrap().mAnimalID = animal;
        herd
    });
    let mut lists = EeUnitsPlayerLists::default();
    lists[PlayerList::Herds] = vec![first, other, last];
    player.lists = Some(Box::new(lists));
    assert_eq!(matching_herds(&world, &player, 3), vec![last as usize, first as usize]);
    assert!(matching_herds(&world, &player, 9).is_empty());
    world.areas_mut().remove_herd(first);
    assert_eq!(matching_herds(&world, &player, 3), vec![last as usize]);
}

#[test]
fn registering_walks_from_the_end() {
    let mut w = World { towns: vec![1, 0, 2], ..Default::default() };
    register(&mut w, 1, 0);
    assert_eq!(w.registered, [2, 1]);
}

#[test]
fn lists_and_groups() {
    let mut w = World { allies: vec![4, 5, 5], ..Default::default() };
    remove_ally(&mut w, 1, 5);
    assert_eq!(w.allies, vec![4, 5]);
    let mut w = World { patrols: vec![76, 77, 78], ..Default::default() };
    remove_patrol_group(&mut w, 1, 77);
    assert_eq!(w.patrols, vec![76, 78]);
    assert_eq!(w.refs, vec![('-', 77)]);
    let mut w = World { complex: true, goal_queues: 2, ..Default::default() };
    unit_removed(&mut w, 9);
    assert_eq!(w.calls.iter().filter(|c| c.0 == ClearGoalQueue).count(), 2);
    let mut w = World { detached: true, goals: 1, active_group: 40, ..Default::default() };
    unit_goal_done(&mut w, 1, 9);
    assert!(w.calls.contains(&(SetDetached, 9, 0, 0)));
    assert!(w.calls.contains(&(GroupRemove, 40, 9, 0)));
}

#[test]
fn class_media_load_and_unload() {
    let mut w = World { stats: vec![0, 100, 200], media: vec![(200, 1, 2)], ..Default::default() };
    load_all_class_media(&mut w, 1);
    assert_eq!(w.list, vec![2]);
    unload_all_class_media(&mut w, 1);
    assert!(w.list.is_empty());
    assert!(w.calls.contains(&(ClassUnloadMedia, 0, 2, 0)));
}

#[test]
fn a_zero_camouflage_delay_is_distinct_from_disabling_the_power() {
    let mut w = crate::World::new();
    let (id, unit) = w.units_mut().insert(Box::new(crate::world::unit::Unit::new(true)), false);
    let c = &mut w.units_mut().get_mut(id).unwrap().complex;
    c.mIsCloakable = true;
    c.mIsCloaked = true;
    c.mCamouflageTimer = 73;
    c.mU32C = 88;
    camouflage_timer(w.units_mut(), unit, Some(0));
    let c = &w.units().get(id).unwrap().complex;
    assert_eq!((c.mIsCloakable, c.mIsCloaked, c.mCamouflageTimer, c.mU32C), (true, true, 0, 88));
    camouflage_timer(w.units_mut(), unit, None);
    let c = &w.units().get(id).unwrap().complex;
    assert_eq!((c.mIsCloakable, c.mIsCloaked, c.mCamouflageTimer, c.mU32C), (false, false, 0, 0));
}

#[test]
fn delay_visits_repeated_wonders_and_wraps_time() {
    let mut world = crate::World::new();
    let (id, wonder) = world.units_mut().insert(Box::new(crate::world::unit::Unit::new(true)), false);
    let mut p = Box::new(crate::world::Player::new());
    p.lists = Some(Box::default());
    p.lists.as_mut().unwrap()[PlayerList::Wonders].extend([wonder, 0, wonder]);
    let player = world.register_unplaced_player(p);
    WonderChange::Delay(-1).update(&mut world, player);
    assert_eq!(world.units().get(id).unwrap().complex.mCloaked, u32::MAX - 1);
}

#[test]
fn wonder_timers_and_resources() {
    let mut w = World { wonders: vec![30], wonder_start: 100, game_time: 555, ..Default::default() };
    delay_wonder_timers(&mut w, 1, -10);
    assert!(w.calls.contains(&(SetCloaked, 30, 90, 0)));
    reset_wonder_timers(&mut w, 1, 2);
    assert_eq!(w.calls.iter().filter(|c| *c == &(SetCloaked, 30, 555, 0)).count(), 2);
    assert_eq!(wonder_time(&mut w, 1, 0), 100);
    set_all_resources(&mut w, 1, 7);
    assert_eq!(w.saved.as_deref().unwrap().mResourceCaps, [0, 0, 7, 7, 7, 7, 7]);
}

#[test]
fn removing_a_unit_leaves_its_region_only_on_a_tile() {
    let mut w = World::default();
    removing_unit(&mut w, 9);
    assert_eq!(w.ops(), vec![RemoveFromTile]);
    let mut w = World { on_tile: true, ..Default::default() };
    removing_unit(&mut w, 9);
    assert_eq!(w.calls.last(), Some(&(InfluenceRemove, 9, 3, 4)));
}

#[test]
fn a_game_result_is_announced_once_for_another_player() {
    let mut w = World::default();
    set_game_result(&mut w, 1, 1);
    set_game_result(&mut w, 1, 1);
    assert_eq!(w.results.len(), 1);
    assert_eq!(w.saved.as_deref().unwrap().mGameResult, 1);
    set_game_result(&mut w, 1, 0);
    assert_eq!(w.saved.as_deref().map_or(0, |s| s.mGameResult), 0);
    // the local player is never announced; the headless simulation keeps it undefeated
    let mut w = World { local: true, prevent_defeat: true, ..Default::default() };
    set_game_result(&mut w, 1, 2);
    assert!(w.ops().contains(&NoDefeatHit));
    assert_eq!(w.saved.as_deref().map_or(0, |s| s.mGameResult), 0);
}

#[test]
fn a_town_adopts_a_free_town_patrol_on_its_hull() {
    let mut w = World {
        towns: vec![20, 21],
        town_patrols: vec![(21, 50)],
        hull: vec![(0, 0), (3, 4)],
        patrols: vec![50, 51],
        points: vec![60],
        ..Default::default()
    };
    assert!(adopt_town_patrol(&mut w, 1, 20));
    assert!(w.calls.contains(&(TownSetPatrol, 20, 51, 0)), "50 is town 21's");
    assert_eq!(w.refs, vec![('+', 51)]);
    let mut w = World::default();
    assert!(!adopt_town_patrol(&mut w, 1, 20));
}

#[test]
fn a_dead_unit_counts_by_its_class() {
    assert_eq!(dead_unit_statistic(1, 0, 5, 1.0), 0, "a resource");
    assert_eq!(dead_unit_statistic(6, 0x11, 5, 1.0), 0, "an animal first");
    assert_eq!(dead_unit_statistic(0x16, 8, 5, 0.0), 14, "a citizen before a hero");
    assert_eq!(dead_unit_statistic(3, 8, 5, 0.0), 15);
    assert_eq!(dead_unit_statistic(3, 2, 5, 2.5), 13);
    assert_eq!(dead_unit_statistic(3, 2, 5, 0.0), 0, "a building does not move");
    assert_eq!(dead_unit_statistic(0xc, 2, 5, 9.0), 0, "a missile");
    assert_eq!(dead_unit_statistic(3, 2, 0xdf, 9.0), 0, "a path point");
}

#[test]
fn a_footprint_is_cleared_onto_waypoints_or_the_free_ring() {
    // the building 0x40 at (3, 4), size 2: units 0x40 (itself), 0x66 (not movable), 0x70 (a waypoint outside), 0x71
    // (no path: every free tile but x 9)
    let mut w = World {
        rect_units: vec![0x40, 0x66, 0x70, 0x71],
        ring: vec![[9, 4], [5, 5], [5, 4]],
        waypoint_unit: Some(0x70),
        valid_mesh_x: Some(5),
        tiles_empty: true,
        ..Default::default()
    };
    // the building's tile is (3, 4) (World::tile)
    clear_footprint(&mut w, 0x40);
    assert_eq!(w.refs[0], ('r', 4), "the rectangle's right: 3 + 2 - 1");
    // The waypoint keeps its z. The two valid ring tiles sample the mesh at their centers.
    assert_eq!(w.moves, vec![(0x70, [0.0; 3]), (0x71, [5.5, 4.5, 10.0]), (0x71, [5.5, 5.5, 11.0])]);
    assert_eq!(w.calls.iter().filter(|c| c.0 == StartIdle).count(), 2);
    // the ring sorted by the distance to the building's top right (4, 4): (5, 4) before (5, 5)
    let moved: Vec<i64> = w.calls.iter().filter(|c| c.0 == MeshValid).map(|c| c.3).collect();
    assert_eq!(moved, vec![4, 5]);
}

#[test]
fn the_tech_tree_reloads_through_a_memory_file() {
    let mut w = World::default();
    let reload = TechTreeReload::save_and_reset(&mut w, 1);
    assert!(!w.ops().contains(&TechLoad));
    reload.restore_with(&mut w, false);
    assert_eq!(w.refs, vec![('t', 0), ('u', 0)]);
    assert!(w.calls.contains(&(TechResetRange, 0, 2, 9)));
    assert!(w.calls.contains(&(TechApplySaved, 0, 1, 0)));
    let unloads: Vec<i64> = w.calls.iter().filter(|c| c.0 == UnloadClassMedia).map(|c| c.2).collect();
    assert_eq!(unloads, vec![31, 32]);
    assert_eq!(w.calls.last(), Some(&(UnloadClassMedia, 0, 32, 0)));
    // a failed load applies nothing
    let mut w = World { tech_load_result: 5, ..Default::default() };
    TechTreeReload::save_and_reset(&mut w, 1).restore_with(&mut w, true);
    assert!(!w.ops().contains(&TechResetRange));
}

#[test]
fn a_class_not_preloaded_leaves_a_warning() {
    let mut w = World { stats: vec![0x90; 8], ..Default::default() };
    media_check(&mut w, 1, 7, true);
    assert_eq!(w.warnings.len(), 1);
    assert_eq!(
        media_warning(b"Archer", true, 3),
        b"The unit Archer BUTTONS might not have been preloaded for player 3 - have a programmer verify this.\n\0"
            .to_vec()
    );
    assert_eq!(&media_warning(b"Archer", false, 3)[..22], b"The unit Archer might ");
    // loaded media: no warning
    let mut w = World { stats: vec![0x90; 8], media: vec![(0x90, 2, 0)], ..Default::default() };
    media_check(&mut w, 1, 7, false);
    assert!(w.warnings.is_empty());
}

/// Parts 1 -> 2 -> 3 with their flags.
struct Chain {
    flags: Vec<[bool; 2]>,
    writes: Vec<(u64, u32, bool)>,
}

impl CloakHost for Chain {
    fn change_cloakable(&mut self, u: u64, value: bool) -> bool {
        if self.flags[u as usize - 1][0] == value {
            return false;
        }
        self.writes.push((u, 0, value));
        self.flags[u as usize - 1][0] = value;
        true
    }
    fn change_cloaked(&mut self, u: u64, value: bool) -> bool {
        if self.flags[u as usize - 1][1] == value {
            return false;
        }
        self.writes.push((u, 1, value));
        self.flags[u as usize - 1][1] = value;
        true
    }
    fn next_part(&mut self, u: u64) -> u64 {
        if u < 3 {
            u + 1
        } else {
            0
        }
    }
}

#[test]
fn the_cloak_chains_walk_the_parts_until_one_is_so() {
    let mut c = Chain { flags: vec![[true, true], [true, true], [false, false]], writes: Vec::new() };
    set_cloakable_chain(&mut c, 1, false);
    // cloakable off down the chain (part 3 already off stops it), then each part uncloaked from its own call up
    assert_eq!(c.writes, vec![(1, 0, false), (2, 0, false), (2, 1, false), (1, 1, false)]);
    let mut c = Chain { flags: vec![[false, false], [false, true], [false, false]], writes: Vec::new() };
    set_cloaked_chain(&mut c, 1, true);
    assert_eq!(c.writes, vec![(1, 1, true)], "part 2 already cloaked stops the walk");
    set_cloakable_chain(&mut c, 2, true);
    assert_eq!(c.writes[1..], [(2, 0, true), (3, 0, true)]);
}

#[test]
fn a_herd_dies_from_its_last_unit() {
    let mut w = World::default();
    kill_herd_units(&mut w, &[0x41, 0x42], false);
    let kills: Vec<u64> = w.calls.iter().filter(|c| c.0 == KillKilled).map(|c| c.1).collect();
    assert_eq!(kills, vec![0x42, 0x41]);
}

#[test]
fn media_report_owns_player_lines_and_walks_only_pooled_units_in_reverse() {
    use crate::ids::{ClassId, PlayerId};
    use crate::units::player::PlayerQuery;
    use crate::world::{Player, Unit, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let class = ClassId::new(7);
    let mut knight = UnitClass::new();
    knight.set_name_bytes(b"Knight");
    world.unit_classes_mut().insert(class, knight);
    let mut upgrade = UnitClassUpgrade::new(Some(class));
    upgrade.fields.mMediaCount = 7;
    let handle = world.register_upgrade(upgrade);
    let mut p = Box::new(Player::new());
    p.rts.mPlayerID = 3;
    p.names.mName = crate::wide_text::WideText::from_bytes(b"Ann");
    p.objects.upgrades = vec![0, handle, 0];
    p.lists.get_or_insert_with(Default::default).warnings = vec![c"one".to_owned(), c"two".to_owned()];
    let players = [0, p.as_handle()];
    world.set_player(PlayerId::new(3).unwrap(), p);
    for id in 1..=3 {
        let mut u = Box::new(Unit::new(true));
        u.unit.mUnitClass = Some(class);
        u.rts.mUnitID = id;
        world.units_mut().insert(u, id != 2);
    }
    assert!(CaptureMedia { players: &players, leaks: false }.read(&world, 0).leaks.is_empty());
    let report = CaptureMedia { players: &players, leaks: true }.read(&world, 0);
    drop(world);
    assert!(report.players[0].is_none());
    assert_eq!(report.leaks.iter().map(|row| row.id).collect::<Vec<_>>(), [3, 1]);
    assert_eq!(report.leaks[0].class_name, "Knight");
    let mut out = Vec::new();
    report.players[1].as_ref().unwrap().write(|bytes| out.extend_from_slice(bytes));
    assert_eq!(out, b"Media Information For Player 3, The Players Name is Ann\n\n\tKnight has a media count of 7\n\n\n\t\tMedia that might not have been loaded correctly:\n\t\tone\t\ttwo");
}

#[test]
fn only_own_units_repatrol() {
    let mut w = World::default();
    add_to_repatrol(&mut w, 1, 0x201);
    add_to_repatrol(&mut w, 1, 0x202);
    add_to_repatrol(&mut w, 1, 0);
    assert_eq!(w.list, vec![0x201]);
}

#[test]
fn a_color_and_its_shade() {
    let (mut color, mut shade) = (ee_base::math::types::GeColor::default(), ee_base::math::types::GeColor::default());
    set_player_color(&mut color, &mut shade, [1.0, 0.5, 0.25]);
    assert_eq!([color.red, color.green, color.blue], [1.0, 0.5, 0.25]);
    assert_eq!([shade.red, shade.green, shade.blue], [1.0f32 * 0.6, 0.5 * 0.6, 0.25 * 0.6]);
}

#[test]
fn a_computer_players_result_names_its_civilization() {
    let mut w = World::default();
    announce_result(&mut w, 1, true);
    assert_eq!(w.ops(), vec![IsHuman]);
    assert_eq!(w.results.len(), 1);
    let line = format_s(b"Player '%s' is victorious! 100%%", b"Rome - (Ann)");
    assert_eq!(line, b"Player 'Rome - (Ann)' is victorious! 100%");
}

#[test]
fn cloak_chain_uses_live_part_links_and_clears_both_flags() {
    use crate::world::unit::{Unit, Units};

    let mut units = Units::new();
    let (child, part) = units.insert(Box::new(Unit::new(true)), false);
    let mut first = Unit::new(true);
    first.complex.mNextPart = Some(child);
    let (_, root) = units.insert(Box::new(first), false);
    set_cloakable_chain(&mut units, root, true);
    set_cloaked_chain(&mut units, root, true);
    let child = &units.get_by_handle(part).unwrap().complex;
    assert!(child.mIsCloakable && child.mIsCloaked);
    set_cloakable_chain(&mut units, root, false);
    for h in [root, part] {
        let fields = &units.get_by_handle(h).unwrap().complex;
        assert!(!fields.mIsCloakable && !fields.mIsCloaked);
    }
}

#[test]
fn finish_load_preserves_each_handle_and_version_before_advancing() {
    let first = u64::MAX - 1;
    let mut w = World { units: vec![first, 17], ..Default::default() };
    finish_units_load(&mut w, 1, -1, 42);
    assert_eq!(
        w.calls,
        [
            (NextUnit, 0, 0, 0),
            (FinishLoad, first, -1, 42),
            (NextUnit, first, 0, 0),
            (FinishLoad, 17, -1, 42),
            (NextUnit, 17, 0, 0)
        ]
    );
}

#[test]
fn nearest_town_reads_one_players_live_slots_in_reverse() {
    use crate::units::player::PlayerQuery;
    let mut world = crate::World::new();
    let mut owner = Box::new(crate::world::Player::new());
    let mut slots = Vec::new();
    for (x, continent) in [(2, 5), (4, 7)] {
        let town = world.towns_mut().alloc_town(owner.as_handle()).1;
        let record = world.towns_mut().get_mut(town).unwrap();
        record.area.tiles.set.insert(ee_base::sparse::EePoint { x, y: 1 });
        record.town.mContinent = continent;
        slots.push(town);
    }
    owner.lists = Some(Box::default());
    owner.lists.as_mut().unwrap()[PlayerList::Towns].extend([slots[0], 0, slots[1]]);
    let handle = world.register_unplaced_player(owner);
    let nearest = |continent| NearestTown { point: (3, 1), continent }.read(&world, handle);
    assert_eq!(nearest(None), slots[1]);
    assert_eq!(nearest(Some(5)), slots[0]);
    assert_eq!(nearest(Some(8)), 0);
}

#[test]
fn patrol_adoption_rechecks_the_towns_live_link() {
    use crate::units::player::PlayerQuery;
    let mut world = crate::World::new();
    let mut owner = Box::new(crate::world::Player::new());
    let town = world.towns_mut().alloc_town(owner.as_handle()).1;
    owner.lists = Some(Box::default());
    owner.lists.as_mut().unwrap()[PlayerList::Towns].extend([0, town]);
    let player = world.register_unplaced_player(owner);
    let route = world.patrol_groups_mut().alloc(Default::default());
    assert_eq!(UnpatrolledTown(0).read(&world, player), None);
    assert_eq!(UnpatrolledTown(1).read(&world, player), Some(town));
    assert!(!OwnsPatrol(route.to_raw()).read(&world, player));
    world.towns_mut().get_mut(town).unwrap().town.mPatrolGroup = Some(route);
    assert!(OwnsPatrol(route.to_raw()).read(&world, player));
    assert_eq!(UnpatrolledTown(1).read(&world, player), None);
}
