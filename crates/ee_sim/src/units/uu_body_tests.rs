use super::*;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
enum Event {
    Media(u64, i32, MediaRequest),
    Create,
    Remove(u64, Removal),
    Place(u64),
}
#[derive(Default)]
struct Mock {
    actions: Vec<(u64, i64)>,
    changed: Vec<(u64, u64)>,
    assigned: Vec<(u64, u64, bool)>,
    attack_goal: u64,
    target: u64,
    replacements: Vec<(u64, [u64; 2])>,
    reset: Vec<u64>,
    ignored: Vec<(u64, u64)>,
    searches: Vec<(u64, u64, [i32; 2], u8)>,
    excluded: Vec<u64>,
    ends: [u64; 2],
    distances: BTreeMap<u64, f32>,
    placements: BTreeMap<u64, Placement>,
    players: BTreeMap<i64, u64>,
    local: u64,
    on_map: bool,
    checked: Vec<[i32; 2]>,
    moved: Vec<(u64, [i32; 2])>,
    waypoint: Option<f32>,
    heights: Vec<(u64, f32)>,
    hp_upgrade: (i32, i32),
    links: BTreeMap<u64, (u64, u64)>,
    pending: Vec<u64>,
    pending_reads: usize,
    walked: Vec<u64>,
    cargo: Vec<u64>,
    emptied: Vec<u64>,
    effects: Vec<(u64, GraphicEffectHandle)>,
    classes: BTreeMap<u64, ClassSummary>,
    class_ids: BTreeMap<i64, u64>,
    unit_classes: BTreeMap<u64, u64>,
    profile: TargetProfile,
    influence: Vec<(u32, [i32; 4])>,
    region_search: Option<(u64, [i32; 4], [i32; 2], f32)>,
    list_search: Option<(u64, [i32; 2])>,
    source: Purchases,
    recipient: Purchases,
    grants: Vec<(u64, u32, usize)>,
    shuffled: Vec<Vec<u32>>,
    acquired: Vec<Acquisition>,
    restored: Vec<(u64, u32, usize)>,
    announcements: Vec<(u64, Vec<u8>)>,
    copied: Vec<(u64, u64)>,
    rebuilt: Vec<u64>,
    children: Vec<(u64, u64)>,
    replanted: Vec<(u64, usize)>,
    applied: Vec<(u64, [[f32; 4]; 4], bool)>,
    closest: Vec<[f32; 3]>,
    log: Vec<Event>,
    vitals: BTreeMap<u64, Health>,
    hits: Vec<(u64, i32)>,
    spawned: BTreeMap<u64, u64>,
    created: Vec<Creation>,
    groups: BTreeMap<usize, Vec<u64>>,
    visited: Vec<usize>,
    stats: Vec<(u64, i32)>,
    unseen: Vec<u64>,
    paid: Vec<(u64, u64)>,
    cast: Option<Cast>,
    visibility: u32,
    producers: Vec<u32>,
    replaced: Vec<(u64, [i32; 2])>,
    neighbors: Option<(Vec<u64>, f32)>,
    inspected: Vec<u64>,
    waiting: BTreeMap<u64, (u64, u64)>,
}

impl Mock {
    fn place(mut self, unit: u64, edit: impl FnOnce(&mut Placement)) -> Self {
        edit(self.placements.entry(unit).or_default());
        self
    }
    fn player(mut self, index: i64, player: u64) -> Self {
        self.players.insert(index, player);
        self
    }
    fn local(mut self, player: u64) -> Self {
        self.local = player;
        self
    }
    fn with_unit_class(mut self, unit: u64, class: u64) -> Self {
        self.unit_classes.insert(unit, class);
        self
    }
    fn with_class(mut self, class: ClassSummary) -> Self {
        self.classes.insert(class.handle, class);
        self
    }
    fn with_class_at(mut self, kind: i64, handle: u64) -> Self {
        self.class_ids.insert(kind, handle);
        self
    }
    fn with_health(mut self, unit: u64, edit: impl FnOnce(&mut Health)) -> Self {
        edit(self.vitals.entry(unit).or_default());
        self
    }
    fn spawn(mut self, class: u64, unit: u64) -> Self {
        self.spawned.insert(class, unit);
        self
    }
}

impl ConstructionHost for Mock {
    fn finish_conversion(&mut self, _unit: u64, _new: u64, _class: u64) {
        panic!("unexpected wall restore")
    }

    fn conversion_source(&self, unit: u64, index: i64) -> (u64, Purchases, ClassSummary) {
        let player = self.players[&index];
        (player, self.purchases(player), self.unit_class(unit))
    }
    fn purchases(&self, player: u64) -> Purchases {
        if player == PLAYER {
            self.recipient.clone()
        } else {
            self.source.clone()
        }
    }
    fn adaptation_source(&self, unit: u64) -> Option<AdaptationSource> {
        Some(AdaptationSource {
            purchases: self.purchases(self.placement(unit).player),
            power_count: 3,
            category: 5,
            random: Default::default(),
        })
    }
    fn shuffle(&mut self, upgrades: &mut [u32], _: &ee_base::random::RandomStream) {
        self.shuffled.push(upgrades.to_vec());
        upgrades.reverse();
    }
    fn acquisition(&mut self, kind: Acquisition) -> (u32, Vec<u8>) {
        self.acquired.push(kind);
        (
            match kind {
                Acquisition::Power { .. } => 77,
                Acquisition::Upgrade(u) => u,
            },
            b"gift".to_vec(),
        )
    }
    fn finish_adaptation(&mut self, grant: AdaptationGrant, name: &[u8]) {
        self.restored.push((grant.player, grant.points, self.log.len()));
        if self.local == grant.player {
            self.announcements.push((grant.source, name.to_vec()));
        }
    }
    fn grant(&mut self, player: u64, upgrade: u32) {
        self.grants.push((player, upgrade, self.log.len()));
    }
    fn copy_from(&mut self, new: u64, source: u64) {
        self.copied.push((new, source));
    }
    fn rebuild(&mut self, complex: u64) {
        self.rebuilt.push(complex);
    }
    fn replace_children(&mut self, unit: u64, new: u64) {
        self.children.push((unit, new));
    }
    fn replant(&mut self, unit: u64) {
        self.replanted.push((unit, self.log.len()));
    }
}

impl UbHost for Mock {
    fn start_action(&mut self, unit: u64, action: i64) {
        self.actions.push((unit, action));
    }
    fn action_changed(&mut self, class: u64, unit: u64) {
        self.changed.push((class, unit));
    }
    fn assign_farm(&mut self, worker: u64, farm: u64, gather: bool) {
        self.assigned.push((worker, farm, gather));
    }
    fn attack_target(&self, _goal: u64) -> u64 {
        self.target
    }
    fn replace_goal_target(&mut self, goal: u64, targets: [u64; 2]) {
        self.replacements.push((goal, targets));
    }
    fn reset_path(&mut self, unit: u64) {
        self.reset.push(unit);
    }
    fn ignore_target(&mut self, unit: u64, target: u64) {
        self.ignored.push((unit, target));
    }
    fn search_near_old(&mut self, unit: u64, target: u64, site: TargetSite) {
        let (selected, tile, radius) = site.center(
            target,
            |_| {
                (self.unit_class(target).category == CATEGORY_GATE)
                    .then(|| self.ends.map(|end| (end, self.distances[&end])))
            },
            |u| self.placement(u).tile,
        );
        self.searches.push((unit, selected, tile, radius));
    }
    fn target_site(&self, unit: u64) -> TargetSite {
        let site = self.placement(unit);
        if site.previous == 0 && site.next == 0 {
            TargetSite::Single(site.tile)
        } else {
            TargetSite::Linked(site.next)
        }
    }
    fn can_target_part(&mut self, _unit: u64, part: u64) -> bool {
        !self.excluded.contains(&part)
    }
    fn attack_goal(&self, _unit: u64) -> u64 {
        self.attack_goal
    }
    fn placement(&self, unit: u64) -> Placement {
        self.placements.get(&unit).copied().unwrap_or_default()
    }
    fn player_id(&self, _player: u64) -> u32 {
        0
    }
    fn tile_exists(&mut self, tile: [i32; 2]) -> bool {
        self.checked.push(tile);
        self.on_map
    }
    fn move_to(&mut self, unit: u64, tile: [i32; 2]) {
        self.moved.push((unit, tile));
    }
    fn waypoint_height(&self, _unit: u64) -> Option<f32> {
        self.waypoint
    }
    fn set_height(&mut self, unit: u64, height: f32) {
        self.heights.push((unit, height));
    }

    fn visibility(&self, _unit: u64, _player: u64) -> u32 {
        self.visibility
    }
    fn calamity_cast(&self, _unit: u64) -> Option<Cast> {
        self.cast
    }
    fn tech_available(&self, _player: u64, _technology: i64) -> bool {
        false
    }
    fn production_classes(&self, _player: u64, class: u64) -> (i32, Vec<u32>) {
        (self.class(class).technology, self.producers.clone())
    }
    fn append_units(&mut self, _player: u64, unit_type: u32, units: &mut Vec<u64>) -> bool {
        if unit_type == 0 {
            return false;
        }
        units.push(u64::from(unit_type));
        true
    }
    fn replace_research(&mut self, unit: u64, change: [i32; 2]) {
        self.replaced.push((unit, change));
    }
    fn resource_neighbors(&mut self, _unit: u64) -> Option<(Vec<u64>, f32)> {
        self.neighbors.take()
    }
    fn waiting_resource(&mut self, unit: u64) -> Option<(u64, u64)> {
        self.inspected.push(unit);
        self.waiting.get(&unit).copied()
    }

    fn next_complex_link(&mut self, player: u64, previous: u64) -> Option<(u64, u64)> {
        self.walked.push(player);
        self.links.get(&previous).copied()
    }
    fn pending_complex(&mut self, _player: u64, index: usize) -> Option<u64> {
        self.pending_reads += 1;
        self.pending.get(index).copied()
    }
    fn raise_max_hp(&mut self, upgrade: u64, factor: f32) -> Option<f32> {
        assert_eq!(upgrade, 60);
        raise_max_hp(self.hp_upgrade.0, &mut self.hp_upgrade.1, factor)
    }
    fn upgradeable_hp(&self, unit: u64, unit_type: u32) -> Option<i32> {
        let hp = self.health(unit).current;
        (self.unit_class(unit).kind as u32 == unit_type && hp > 0).then_some(hp)
    }

    fn unload_last(&mut self, container: u64) -> Option<u64> {
        assert_eq!(container, UNIT);
        self.cargo.pop()
    }
    fn clear_garrison(&mut self, unit: u64) {
        self.emptied.push(unit);
    }
    fn damage_pair(&self, transfer: DamageTransfer) -> Option<DamageEffect> {
        let (source, target) = transfer.sources(|key| self.unit_class(key), |key| self.health(key).built)?;
        assert_eq!(source.raw(), 81);
        Some(DamageEffect { provider: Default::default(), graphic: target, threshold: 0.5 })
    }
    fn create_damage_effect(&mut self, _: crate::world::effects::Provider, unit: u64, effect: GraphicEffectHandle) {
        self.effects.push((unit, effect))
    }
    fn unit_class(&self, unit: u64) -> ClassSummary {
        self.class(*self.unit_classes.get(&unit).unwrap_or(&0))
    }
    fn class(&self, handle: u64) -> ClassSummary {
        self.classes.get(&handle).copied().unwrap_or(ClassSummary { handle, ..Default::default() })
    }
    fn class_at(&self, unit_type: i64) -> ClassSummary {
        self.class_ids
            .get(&unit_type)
            .map(|&handle| ClassSummary { handle, kind: unit_type, ..Default::default() })
            .unwrap_or_default()
    }
    fn target_search(&mut self, _: u64, tile: Option<[i32; 2]>, scale: f32) -> Option<TargetSearch> {
        self.profile.search(tile, scale, |player, area| {
            self.influence.push((player, area));
            true
        })
    }
    fn search_regions(&mut self, unit: u64, area: [i32; 4], tile: [i32; 2], scale: f32) -> u64 {
        self.region_search = Some((unit, area, tile, scale));
        99
    }
    fn search_list(&mut self, unit: u64, tile: [i32; 2]) -> u64 {
        self.list_search = Some((unit, tile));
        88
    }

    fn location_matrix(&mut self, unit: u64) -> [[f32; 4]; 4] {
        self.applied.iter().rev().find(|entry| entry.0 == unit).map_or([[0.0; 4]; 4], |entry| entry.1)
    }

    fn closest_tile(&mut self, point: [f32; 3]) -> [i32; 2] {
        self.closest.push(point);
        [0, 3]
    }
    fn set_transform(&mut self, unit: u64, matrix: &[[f32; 4]; 4], update_tiles: bool) {
        self.applied.push((unit, *matrix, update_tiles));
    }
    fn health(&self, unit: u64) -> Health {
        self.vitals.get(&unit).copied().unwrap_or_default()
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        self.hits.push((unit, value));
        self.vitals.entry(unit).or_default().current = value;
    }
    fn deselect(&mut self, _unit: u64) {}
    fn update_group(&mut self, slot: usize, (_player, unit): (u64, u64), replacement: Option<u64>) {
        self.visited.push(slot);
        if let Some(group) = self.groups.get_mut(&slot) {
            if group.contains(&unit) {
                if let Some(new) = replacement {
                    group.push(new)
                } else {
                    group.retain(|&u| u != unit)
                }
            }
        }
    }
    fn class_media(&mut self, player: u64, unit_type: i32, request: MediaRequest) {
        self.log.push(Event::Media(player, unit_type, request))
    }
    fn create(&mut self, request: Creation) -> u64 {
        self.log.push(Event::Create);
        self.created.push(request);
        self.spawned.get(&request.class).copied().unwrap_or_default()
    }
    fn swap_queues(&mut self, unit: u64, _new: u64) -> (u64, bool) {
        let old = self.placement(unit).complex;
        (old, self.placement(old).previous == 0)
    }
    fn reset_production(&mut self, _unit: u64) {}
    fn remove(&mut self, unit: u64, reason: Removal) {
        self.log.push(Event::Remove(unit, reason))
    }
    fn drop_unsuited_goals(&mut self, _unit: u64) {}
    fn reset_stats(&mut self, player: u64, series: i32) {
        self.stats.push((player, series))
    }
    fn lower_death_stat(&mut self, _unit: u64) -> Option<i32> {
        None
    }
    fn energy_wall(&mut self, _unit: u64, _gate: bool) {}
    fn add_unseen(&mut self, unit: u64) {
        self.unseen.push(unit)
    }
    fn pay(&mut self, player: u64, class: u64) {
        self.paid.push((player, class))
    }
    fn pay_placed_site(&mut self, _unit: u64) {}
}

const UNIT: u64 = 10;
const NEW_UNIT: u64 = 20;
const CLASS: u64 = 30;
const PLAYER: u64 = 40;

#[test]
fn a_flaming_archer_converts_to_the_plain_class_without_the_power() {
    let mut h = Mock::default()
        .player(2, PLAYER)
        .with_unit_class(UNIT, CLASS)
        .with_class(ClassSummary { handle: CLASS, kind: UNIT_TYPE_ARCH05_COMPOSITE_BOW_FLAMING, ..Default::default() })
        .with_class_at(UNIT_TYPE_ARCH05_COMPOSITE_BOW, 31)
        .spawn(31, NEW_UNIT)
        .with_health(UNIT, |v| {
            v.current = 1;
            v.maximum = 2;
        });
    let new = convert_unit(&mut h, UNIT, 2, false);
    // the copy is made of the plain class; no complex unit (the mock's): nothing else of the new unit is asked
    assert_eq!(new, 0);
    assert_eq!(h.created[0].class, 31);
    assert_eq!(h.visited, (0..20).collect::<Vec<_>>());
    assert!(h.stats.is_empty());
    // Conversion passed a unit handle to the media class lookup, selecting
    // index zero despite the unit's nonzero class. Check both ordering and slot.
    assert_eq!(
        h.log,
        [
            Event::Media(PLAYER, 0, MediaRequest::Load(0x7f)),
            Event::Create,
            Event::Media(PLAYER, 0, MediaRequest::Unload),
            Event::Remove(UNIT, Removal::Converted)
        ]
    );
}

#[test]
fn a_converted_town_center_grants_a_missing_power_and_becomes_a_settlement() {
    let mut h = Mock::default()
        .player(1, PLAYER)
        .with_unit_class(UNIT, CLASS)
        .with_class(ClassSummary { handle: CLASS, kind: UNIT_TYPE_TOWN_CENTER, ..Default::default() })
        .with_health(UNIT, |v| v.built = true)
        .local(PLAYER)
        .with_class_at(UNIT_TYPE_SETTLEMENT, 32);
    h.recipient.powers.push(CIV_POWER_ADAPTATION as i32);
    h.recipient.points = 12;
    h.source.powers.push(0x27);
    convert_unit(&mut h, UNIT, 1, true);
    assert_eq!(h.acquired, [Acquisition::Power { power: 0x27, category: 5 }]);
    assert_eq!(h.grants[0].1, 77);
    assert_eq!(h.restored, [(PLAYER, 12, h.grants[0].2)]);
    assert!(h.shuffled.is_empty());
    assert_eq!(h.announcements, [(UNIT, b"gift".to_vec())]);
    assert_eq!(h.created[0].class, 32);
    // the conversion's statistics: the new owner's series 5, then the building series of the old owner
    assert_eq!(h.stats[0], (PLAYER, 5));
    assert_eq!(h.stats[1].1, 4);
}

#[test]
fn without_a_power_to_grant_a_shuffled_upgrade_is_given() {
    let mut h = Mock::default()
        .player(1, PLAYER)
        .with_unit_class(UNIT, CLASS)
        .with_class(ClassSummary { handle: CLASS, kind: UNIT_TYPE_SETTLEMENT, ..Default::default() })
        .with_health(UNIT, |v| v.built = true);
    h.recipient.powers.push(CIV_POWER_ADAPTATION as i32);
    h.source.upgrades = vec![56, 55, 54];
    h.recipient.upgrades = vec![54];
    convert_unit(&mut h, UNIT, 1, false);
    assert_eq!(h.shuffled, [vec![56, 55, 54]]);
    assert_eq!(h.acquired, [Acquisition::Upgrade(55)]);
    assert_eq!(h.grants[0].1, 55);
    assert!(h.announcements.is_empty());
}

#[test]
fn a_replaced_unit_keeps_its_hit_point_share_and_groups() {
    let mut h = Mock::default()
        .spawn(CLASS, NEW_UNIT)
        .place(NEW_UNIT, |p| p.complex = NEW_UNIT)
        .place(UNIT, |p| p.complex = UNIT)
        .with_health(UNIT, |v| {
            v.current = 1;
            v.maximum = 4;
        })
        .with_health(NEW_UNIT, |v| v.maximum = 10)
        .place(UNIT, |p| p.player = PLAYER)
        .place(NEW_UNIT, |p| p.player = PLAYER);
    h.groups.insert(3, vec![9, UNIT]);
    let new = replace_unit(&mut h, UNIT, 1, CLASS);
    assert_eq!(new, NEW_UNIT);
    // lrintf(10 * 0.25) = 2 (round half to even)
    assert_eq!(h.hits, [(NEW_UNIT, 2)]);
    assert_eq!(h.groups[&3], [9, UNIT, NEW_UNIT]);
    assert_eq!(h.log.last(), Some(&Event::Remove(UNIT, Removal::Replaced)));
    assert_eq!(h.copied, [(NEW_UNIT, UNIT)]);
    assert_eq!(h.children, [(UNIT, NEW_UNIT)]);
}

#[test]
fn a_detached_gate_child_does_not_replace_its_siblings() {
    let mut h = Mock::default()
        .spawn(CLASS, NEW_UNIT)
        .place(NEW_UNIT, |p| p.complex = NEW_UNIT)
        .place(UNIT, |p| p.complex = UNIT);
    assert_eq!(replace(&mut h, Replacement { unit: UNIT, player: 1, class: CLASS }, false), NEW_UNIT);
    assert!(h.children.is_empty());
}

#[test]
fn an_airport_site_sets_every_part_to_one_hit_point() {
    let mut h = Mock { visibility: 1, ..Default::default() }
        .with_class_at(UNIT_TYPE_AIRPORT, CLASS)
        .spawn(CLASS, UNIT)
        .place(UNIT, |p| p.next = 11)
        .place(11, |p| p.next = 12)
        .with_unit_class(UNIT, CLASS)
        .with_class(ClassSummary { handle: CLASS, kind: UNIT_TYPE_GRANARY, ..Default::default() });
    make_building(&mut h, PLAYER, UNIT_TYPE_AIRPORT, 3, 4, |h, player| h.log.push(Event::Place(player)));
    assert_eq!(h.hits, [(UNIT, 1), (11, 1), (12, 1)]);
    assert_eq!(h.unseen, [UNIT]);
    assert_eq!(h.paid, [(PLAYER, CLASS)]);
    assert_eq!(h.log.last(), Some(&Event::Place(PLAYER)));
    assert_eq!(h.replanted, [(UNIT, h.log.len())]);
    assert!(h.created[0].foundation);
    assert_eq!(h.created[0].tile, [3, 4]);
}

#[test]
fn find_target_near_searches_the_ceiling_radius_when_enemies_are_near() {
    let mut h = Mock {
        profile: TargetProfile { range: 2.2, sight: 1.5, player_id: 7, attacks: true, ..Default::default() },
        ..Default::default()
    };
    assert_eq!(find_target_near(&mut h, UNIT, [10, 20], 1.), 99);
    assert_eq!(h.influence, [(7, [23, 7, 13, 17])]);
    assert_eq!(h.region_search, Some((UNIT, [23, 7, 13, 17], [10, 20], 1.)));
}

#[test]
fn a_unit_without_attack_searches_nothing() {
    let mut h = Mock::default();
    h.profile.range = 2.;
    assert_eq!(find_target_near(&mut h, UNIT, [1, 1], 1.), 0);
    assert!(h.influence.is_empty());
    assert!(h.region_search.is_none());
}

#[test]
fn anti_air_search_uses_the_list_only_for_nearby_queries() {
    let mut h = Mock::default();
    let mut class = crate::world::UnitClass::new();
    class.fields.mAmmoType = AMMO_ANTI_AIR as i32;
    class.fields.mCategory = CATEGORY_BUILDING_PRIEST as u32;
    let mut u = crate::world::Unit::new(true);
    u.rts.mTileX = 10;
    u.rts.mTileY = 20;
    u.complex.mSight = 2.;
    h.profile = TargetProfile::read(&crate::World::new(), &u, Some(&class));
    assert_eq!(find_nearby_target(&mut h, UNIT), 88);
    assert_eq!(h.list_search, Some((UNIT, [10, 20])));
    assert_eq!(find_target_near(&mut h, UNIT, [1, 2], 1.), 99);
    assert_eq!(h.region_search, Some((UNIT, [2, 1, 1, 2], [1, 2], 1.)));
    assert!(h.influence.is_empty());
}

#[test]
fn update_unit_tile_snaps_an_off_map_unit_and_follows_its_waypoint_height() {
    let mut h = Mock { waypoint: Some(4.), ..Default::default() };
    let mut matrix = ee_base::math::types::GeTransformation::IDENTITY.m;
    matrix[0][3] = -1.5;
    matrix[1][3] = 2.5;
    matrix[2][3] = 7.0;
    assert_eq!(update_unit_tile(&mut h, &matrix, UNIT), [0, 3]);
    assert_eq!(h.checked, [[-2, 2]]);
    assert_eq!(h.closest, [[-1.5, 2.5, 7.0]]);
    assert_eq!(h.applied, [(UNIT, matrix, false)]);
    assert_eq!(h.moved, [(UNIT, [0, 3])]);
    assert_eq!(h.heights, [(UNIT, 4.)]);
}

#[test]
fn update_unit_tile_moves_a_unit_on_the_map() {
    let mut h = Mock { on_map: true, ..Default::default() };
    let mut matrix = ee_base::math::types::GeTransformation::IDENTITY.m;
    matrix[0][3] = 1.5;
    matrix[1][3] = 2.5;
    assert_eq!(update_unit_tile(&mut h, &matrix, UNIT), [1, 2]);
    assert_eq!(h.applied, [(UNIT, matrix, true)]);
    assert!(h.closest.is_empty());
}

#[test]
fn recompute_area_effects_skips_the_pending_list() {
    use crate::units::player::PlayerQuery;
    use crate::units::player_lists::{EeUnitsPlayerLists, PlayerList};
    let mut world = crate::World::new();
    let (id, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let pending = world.units_mut().get_mut(id).unwrap();
    pending.unit.mComplexUnit = Some(id);
    // An unresolved template cannot be visited until the unit joins the active list.
    crate::units::uc_body::UnitEdit::AddGeneratedEffect(crate::ids::AreaEffectHandle::from_raw(11).unwrap())
        .apply_in(&mut world, handle)
        .unwrap();
    let mut owner = Box::new(crate::world::Player::new());
    let mut lists = Box::<EeUnitsPlayerLists>::default();
    lists[PlayerList::Pending].push(handle);
    owner.lists = Some(lists);
    let player = world.register_unplaced_player(owner);
    GeneratedEffects.read(&world, player);
}

#[test]
fn the_hit_point_upgrade_scales_the_upgrade_then_the_units() {
    let mut h = Mock { hp_upgrade: (100, 200), ..Default::default() };
    upgrade_hit_points(&mut h, 60, 3, 0.5, 0);
    assert_eq!(h.hp_upgrade.1, 250);
    assert!(h.walked.is_empty());
}

#[test]
fn upgrade_uses_the_unrounded_ratio_and_skips_absent_base() {
    let mut maximum = 10;
    assert_eq!(raise_max_hp(0, &mut maximum, 1.), None);
    assert_eq!(maximum, 10);
    assert_eq!(raise_max_hp(1, &mut maximum, 0.5), Some(1.05));
    assert_eq!(maximum, 10);
    assert_eq!(raise_max_hp(20, &mut maximum, -1.), Some(-1.));
    assert_eq!(maximum, 1);
}

#[test]
fn the_hit_point_upgrade_scales_the_players_complex_units_of_the_type() {
    // ratio (100 * 0.5 + 200) / 200 = 1.25: unit 1 (complex, of the type, 8 hit points) becomes 10; unit 2 is not complex
    let mut h = Mock {
        hp_upgrade: (100, 200),
        links: BTreeMap::from([(0, (1, 1)), (1, (2, 0))]),
        pending: vec![0, 7],
        ..Default::default()
    }
    .with_unit_class(7, CLASS)
    .with_health(7, |v| v.current = 4)
    .with_unit_class(1, CLASS)
    .with_class(ClassSummary { handle: CLASS, kind: 3, ..Default::default() })
    .with_health(1, |v| v.current = 8);
    upgrade_hit_points(&mut h, 60, 3, 0.5, PLAYER);
    assert_eq!(h.hits, [(1, 10), (7, 5)]);
    assert_eq!(h.pending_reads, 3);
}

#[test]
fn the_functor_scales_a_living_unit_of_its_type() {
    let mut h = Mock::default()
        .with_unit_class(UNIT, CLASS)
        .with_class(ClassSummary { handle: CLASS, kind: 3, ..Default::default() })
        .with_health(UNIT, |v| v.current = 3);
    hit_point_apply(&mut h, 4, 1.5, UNIT);
    assert!(h.hits.is_empty(), "another type");
    hit_point_apply(&mut h, 3, 1.5, UNIT);
    // lrintf(4.5) = 4
    assert_eq!(h.hits, [(UNIT, 4)]);
}

#[test]
fn upgrade_text_preserves_the_resource_adapters_inverted_result() {
    assert_eq!(upgrade_text(0.105, None, || None, || false), b":  11%");
    assert!(upgrade_text(0.105, Some(vec![1]), || panic!(), || panic!()).is_empty());
    assert!(upgrade_text(0.105, None, || Some(vec![2]), || panic!()).is_empty());
    assert!(upgrade_text(0.105, None, || None, || true).is_empty());
}

#[test]
fn the_waiting_gatherer_is_the_first_waiting_gather_goal_on_the_unit() {
    let mut h = Mock {
        neighbors: Some((vec![1, 2, 3], 1.25)),
        waiting: BTreeMap::from([(1, (11, NEW_UNIT)), (2, (12, UNIT)), (3, (13, UNIT))]),
        ..Default::default()
    };
    assert_eq!(waiting_gatherer(&mut h, UNIT), 13);
    assert_eq!(h.inspected, [1, 3]);
    assert_eq!(waiting_gatherer(&mut h, UNIT), 0);
}

#[test]
fn production_revisits_accumulated_units_only_after_a_successful_search() {
    let mut h = Mock { producers: vec![1, 0, 2], ..Default::default() }.with_class(ClassSummary {
        handle: CLASS,
        technology: 66,
        ..Default::default()
    });
    replace_queued_technology(&mut h, PLAYER, CLASS, 84);
    assert_eq!(h.replaced, [(1, [66, 84]), (1, [66, 84]), (2, [66, 84])]);
}

#[test]
fn the_class_graphic_follows_the_tile_size() {
    let mut w = crate::World::new();
    let mut p = Box::new(crate::world::Player::new());
    let id = crate::ids::PlayerId::new(1).unwrap();
    for index in [FOUNDATION_1, FOUNDATION_2, FOUNDATION_3, UNIT_TYPE_FOUNDATION6X6, UNIT_TYPE_FOUNDATION_AIRPORT] {
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.links.mModel = GraphicObjectHandle::from_raw(index as usize);
        let slot = index as usize;
        if p.objects.upgrades.len() <= slot {
            p.objects.upgrades.resize(slot + 1, 0);
        }
        p.objects.upgrades[slot] = w.register_upgrade(stats);
    }
    w.set_player(id, p);
    let mut class = crate::world::UnitClass::new();
    for (size, upgrade) in
        [(1, FOUNDATION_1), (2, FOUNDATION_2), (3, FOUNDATION_3), (4, FOUNDATION_3), (5, UNIT_TYPE_FOUNDATION6X6)]
    {
        class.fields.mTileSize = size;
        assert_eq!(foundation_graphic(&w, Some(id), Some(&class)).raw(), upgrade as usize);
    }
    class.fields.mUnitType = UNIT_TYPE_AIRPORT as u32;
    assert_eq!(foundation_graphic(&w, Some(id), Some(&class)).raw(), UNIT_TYPE_FOUNDATION_AIRPORT as usize);
    assert!(foundation_graphic(&w, None, Some(&class)).is_null());
    class.fields.mUnitType = UNIT_TYPE_ROBOTIC_FARM as u32;
    let mut fallow = crate::world::UnitClass::new();
    fallow.links.mModel = GraphicObjectHandle::from_raw(21);
    w.unit_classes_mut().insert(crate::ids::ClassId::new(UNIT_TYPE_SPACE_FALLOW_FARM as u16), fallow);
    assert_eq!(foundation_graphic(&w, None, Some(&class)).raw(), 21);
}

#[test]
fn a_linked_target_hands_the_attack_to_its_next_live_piece() {
    let mut h = Mock { attack_goal: 70, target: 60, ..Default::default() }
        .place(60, |p| p.next = 61)
        .place(61, |p| p.next = 62);
    find_new_target_near_old(&mut h, UNIT, 60);
    assert_eq!(h.ignored, [(UNIT, 60)]);
    assert_eq!(h.replacements, [(70, [60, 61])]);
    assert_eq!(h.actions, [(UNIT, ACTION_CHECK_RANGE)]);
    assert_eq!(h.reset, [UNIT]);
    assert!(h.searches.is_empty());
}

#[test]
fn a_lone_target_searches_two_tiles_around_it() {
    let mut h = Mock::default().place(60, |p| p.tile = [5, 6]);
    find_new_target_near_old(&mut h, UNIT, 60);
    assert_eq!(h.searches, [(UNIT, 60, [5, 6], 2)]);
}

#[test]
fn skipped_gate_part_searches_around_the_closer_end_preferring_first_on_ties() {
    let mut h = Mock {
        excluded: vec![61],
        ends: [71, 72],
        distances: BTreeMap::from([(71, 4.), (72, 1.)]),
        ..Default::default()
    }
    .with_unit_class(60, CLASS)
    .with_class(ClassSummary { handle: CLASS, category: CATEGORY_GATE, ..Default::default() })
    .place(60, |p| p.next = 61)
    .place(61, |p| p.next = 62)
    .place(71, |p| p.tile = [1, 2])
    .place(72, |p| p.tile = [3, 4]);
    find_new_target_near_old(&mut h, UNIT, 60);
    h.distances.insert(72, 4.);
    find_new_target_near_old(&mut h, UNIT, 60);
    assert_eq!(h.searches, [(UNIT, 72, [3, 4], 1), (UNIT, 71, [1, 2], 1)]);
}

#[test]
fn the_constants_are_the_headers() {
    // CIV_POWER_* are checked here (header_consts.rs does not know the prefix)
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/tech_consts.rs")).unwrap();
    for (name, value) in [
        ("kCivPowerFlamingArrows", CIV_POWER_FLAMING_ARROWS),
        ("kCivPowerCrusaders", CIV_POWER_CRUSADERS),
        ("kCivPowerEmissaries", CIV_POWER_EMISSARIES),
        ("kCivPowerAdaptation", CIV_POWER_ADAPTATION),
    ] {
        let line = text.lines().find(|l| l.trim_start().starts_with(&format!("{name} ="))).unwrap();
        let v = line.split('=').nth(1).unwrap().split(',').next().unwrap().trim();
        let parsed = if let Some(hex) = v.strip_prefix("0x") {
            i64::from_str_radix(hex, 16).unwrap()
        } else {
            v.parse().unwrap()
        };
        assert_eq!(parsed, value, "{name}");
    }
}

#[test]
fn priest_destination_preserves_the_callers_point_until_a_technology_is_available() {
    let mut h = Mock::default();
    let mut out = [4., 5., 6.];
    helicopter_priest_destination(&mut h, UNIT, &mut out);
    assert_eq!(out, [4., 5., 6.]);
    h.cast = Some(Cast { target: [2., 4., 7.], origin: [2., -14., 7.], range: 10 });
    helicopter_priest_destination(&mut h, UNIT, &mut out);
    assert_eq!(out, [2., -5., 7.]);
}

#[test]
fn complex_link_follows_changes_to_the_list_between_callbacks() {
    use crate::world::unit::Unit;
    let mut w = crate::World::new();
    let units = w.units_mut();
    let (first, start) = units.insert(Box::new(Unit::new(false)), false);
    let (next, linked) = units.insert(Box::new(Unit::new(false)), false);
    let (target, complex) = units.insert(Box::new(Unit::new(true)), true);
    units.get_mut(first).unwrap().rts.mNext = Some(next);
    units.get_mut(next).unwrap().unit.mComplexUnit = Some(target);
    let next = |world: &crate::World| {
        let unit = crate::units::player_units::next_unit_in(world, 0, start)?;
        (unit != 0).then(|| (unit, complex_in(world, unit)))
    };
    assert_eq!(next(&w), Some((linked, complex)));
    w.units_mut().remove(target);
    assert_eq!(next(&w), Some((linked, 0)));
    w.units_mut().get_mut(first).unwrap().rts.mNext = None;
    assert_eq!(next(&w), None);
}

#[test]
fn influence_regions_use_search_order_and_signed_truncation() {
    let area = [31, -7, 20, 4];
    let rect = influence_rect(area, 4).unwrap();
    assert_eq!([rect.left, rect.top, rect.right, rect.bottom], [-1, 1, 5, 7]);
    assert!(influence_rect(area, 0).is_none());
    assert!(influence_rect(area, -1).is_none());
}

#[test]
fn adaptation_format_preserves_the_remaining_bytes() {
    assert_eq!(adaptation_message(b"\xff%s:%s", b"name"), b"\xffname:%s");
    assert_eq!(adaptation_message(b"literal", b"name"), b"literal");
}

#[test]
fn an_upgrade_splits_into_its_category_and_level() {
    assert_eq!(split_upgrade(0x0003_0002), (3, 2));
}

#[test]
fn passengers_transfer_last_first_with_the_receiving_player() {
    let mut host = Mock { cargo: vec![47, 75], ..Default::default() };
    let mut transfers = Vec::new();
    move_passengers(&mut host, PLAYER, UNIT, |_, passenger, player| transfers.push((passenger, player)));
    assert_eq!(transfers, [(75, PLAYER), (47, PLAYER)]);
}

#[test]
fn replacement_uses_old_damage_threshold_and_new_effect_only_when_built() {
    let mut h = Mock::default()
        .with_unit_class(UNIT, CLASS)
        .with_unit_class(NEW_UNIT, 32)
        .with_class(ClassSummary {
            handle: CLASS,
            damage_effect: GraphicEffectHandle::from_raw(81),
            ..Default::default()
        })
        .with_class(ClassSummary {
            handle: 32,
            damage_effect: GraphicEffectHandle::from_raw(82),
            ..Default::default()
        });
    damage_effect(&mut h, UNIT, NEW_UNIT, UNIT, 0.1);
    h = h.with_health(UNIT, |v| v.built = true);
    damage_effect(&mut h, UNIT, NEW_UNIT, UNIT, 0.5);
    assert!(h.effects.is_empty());
    damage_effect(&mut h, UNIT, NEW_UNIT, UNIT, 0.49);
    assert_eq!(h.effects, [(NEW_UNIT, GraphicEffectHandle::from_raw(82))]);
}

#[test]
fn conversion_clears_only_the_new_queue_even_without_a_source_wall() {
    use crate::units::step::UnitStep;
    use crate::world::Unit;
    let mut world = crate::World::new();
    let mut create = || {
        let mut u = Box::new(Unit::new(true));
        u.complex.mBuildQueue.push(Default::default());
        world.units_mut().insert(u, true).1
    };
    let old = create();
    let new = create();
    assert_eq!(UnitStep::new(&mut world, new, false).conversion_state(old, 0), None);
    assert_eq!(world.units().get_by_handle(old).unwrap().complex.mBuildQueue.len(), 1);
    assert!(world.units().get_by_handle(new).unwrap().complex.mBuildQueue.is_empty());
}

#[test]
fn inactive_influence_skips_the_walk_but_nearby_anti_air_still_uses_the_list() {
    let mut profile = TargetProfile { attacks: true, range: 2., tile: [1, -2], ..Default::default() };
    assert_eq!(
        profile.search(None, 1.5, |_, area| {
            assert_eq!(area, [1, -2, 4, -5]);
            false
        }),
        None
    );
    profile.attacks = false;
    profile.anti_air = true;
    assert_eq!(profile.search(None, 1., |_, _| panic!("no influence test")), Some(TargetSearch::AlongList([1, -2])));
    assert_eq!(profile.search(Some([1, -2]), 1., |_, _| panic!("no influence test")), None);
}

#[test]
fn gate_walk_rejects_a_reused_predecessor_and_compares_the_live_ends() {
    let mut world = crate::World::new();
    let mut insert = |x: f32| {
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.physical_model.location.m[0][3] = x;
        world.units_mut().insert(unit, true)
    };
    let (_, origin) = insert(0.);
    let (first, _) = insert(1.);
    let (middle, carrier) = insert(4.);
    let (last, tail) = insert(3.);
    let units = world.units_mut();
    units.get_mut(first).unwrap().complex.mNextPart = Some(middle);
    units.get_mut(middle).unwrap().complex.mPreviousPart = Some(first);
    units.get_mut(middle).unwrap().complex.mNextPart = Some(last);
    units.get_mut(last).unwrap().complex.mPreviousPart = Some(middle);
    assert!(matches!(TargetSite::read(&world,tail),TargetSite::Linked(next) if next==carrier));
    assert_eq!(
        crate::units::uu_cases::gate_candidates(&world, world.units().get(last).unwrap(), origin),
        [(carrier, 16.), (tail, 9.)]
    );
    world.units_mut().get_mut(last).unwrap().rts.mTileX = 6;
    world.units_mut().get_mut(middle).unwrap().rts.mTileY = 7;
    assert_eq!(TargetSite::Linked(carrier).search(&world, origin, tail), (carrier, [0, 7], 1, 0));
    let gate = crate::ids::ClassId::new(1);
    let mut class = crate::world::UnitClass::new();
    class.fields.mCategory = CATEGORY_GATE as u32;
    world.unit_classes_mut().insert(gate, class);
    world.units_mut().get_mut(last).unwrap().unit.mUnitClass = Some(gate);
    assert_eq!(TargetSite::Linked(tail).search(&world, origin, tail), (tail, [6, 0], 1, 0));
    world.units_mut().get_mut(middle).unwrap().physical_model.location.m[0][3] = 2.;
    assert_eq!(TargetSite::Linked(tail).search(&world, origin, tail), (carrier, [0, 7], 1, 0));
    world.units_mut().remove(first).unwrap();
    world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let unit = world.units().get(last).unwrap();
    assert_eq!(crate::units::cu_inline::outermost_carrier(world.units(), unit).as_handle(), tail);
}

#[test]
fn adaptation_restores_the_recipient_even_if_the_source_loses_its_owner() {
    let mut world = crate::World::new();
    let owner = crate::ids::PlayerId::new(1).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.names.mName = crate::wide_text::WideText::from_bytes(b"after");
    player.objects.mColor.red = 0.25;
    let recipient = player.as_handle();
    world.set_player(owner, player);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mPlayer = Some(owner);
    let (id, handle) = world.units_mut().insert(unit, false);
    let grant = AdaptationGrant { source: handle, player: recipient, points: 42 };
    let (colour, name) =
        grant.sender(&crate::units::step::UnitStep::new(&mut world, handle, false), recipient).unwrap();
    assert_eq!((colour[0], name), (0.25, b"after".to_vec()));
    assert!(grant.sender(&crate::units::step::UnitStep::new(&mut world, handle, false), 0).is_none());
    world.units_mut().get_mut(id).unwrap().rts.mPlayer = None;
    grant.restore(&mut world);
    assert_eq!(world.player(owner).unwrap().civilization.mAvailablePoints, 42);
    assert!(grant.sender(&crate::units::step::UnitStep::new(&mut world, handle, false), recipient).is_none());
}

#[test]
fn conversion_preserves_a_staged_recipient_and_the_original_unit_class() {
    use crate::units::player::PlayerQuery;
    use crate::world::{Player, Unit, UnitClass};
    let mut world = crate::World::new();
    let id = crate::ids::ClassId::new(2);
    let mut class = UnitClass::new();
    class.fields.mTechnology = 73;
    world.unit_classes_mut().insert(id, class);
    let mut unit = Box::new(Unit::new(false));
    unit.unit.mUnitClass = Some(id);
    let unit = world.units_mut().insert(unit, false).1;
    let mut recipient = Box::new(Player::new());
    recipient.civilization.mAvailablePoints = 17;
    let staged = world.register_unplaced_player(recipient);
    let (player, purchases, source) = ConversionSource(unit).read(&world, staged);
    assert_eq!(player, staged);
    assert_eq!(purchases.unwrap().points, 17);
    assert_eq!(source.technology, 73);
    assert_eq!(Producers(source.handle).read(&world, staged), (73, Vec::new()));
    assert_eq!(Producers(0).read(&world, 0), (0, Vec::new()));
}
