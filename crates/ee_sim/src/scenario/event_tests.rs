use super::*;
use std::collections::BTreeMap;

/// A world of one player, its unit class and upgrade, the effect table and the units (fake handles), recording
/// every statement.
#[derive(Default)]
struct Fake {
    effects: Vec<EeScenarioEvEffect>,
    player: Box<EeUnitsPlayerFields>,
    class: Box<EeUnitsUnitClassFields>,
    upgrade: Box<EeUnitsUnitClassUpgradeFields>,
    upgrade_slot: Option<StatsHandle>,
    events: Vec<Vec<i32>>,
    pending: Vec<u64>,
    upgrades: Vec<(u64, usize)>,
    group_class: u64,
    group_first: u64,
    node: Option<TechNodeId>,
    button: usize,
    replacement: u64,
    hp: Vec<(u64, i32)>,
    sight: Vec<(u64, bool)>,
    buttons: Vec<(TechNodeId, u32)>,
    media: Vec<(u64, u32, MediaSlot, usize)>,
    groups: Vec<usize>,
    paths: Vec<u32>,
    path_members: Vec<u32>,
    copies: Vec<(Option<StatsHandle>, Option<StatsHandle>)>,
    queued: Vec<(u64, u64, i32)>,
    replaced: Vec<(u64, i32, u64)>,
    restored: Vec<(u64, usize)>,
    carried: Option<u64>,
    /// unit handle -> (hit points, complex, next)
    units: BTreeMap<u64, (u64, bool, u64)>,
    unit_reads: Vec<u64>,
    capture: bool,
    player_edits: usize,
    enabled: bool,
    names: Vec<(Option<StatsHandle>, f32)>,

    next_event: Option<Vec<i32>>,
    records: Vec<Record>,
    steps: Vec<(u32, bool, i32)>,
    walks: Vec<[i32; 5]>,
    rescales: Vec<(i32, u32, i32)>,
    of_type: Vec<u64>,
    class_sets: BTreeMap<u32, Vec<u64>>,
    visited_classes: Vec<u64>,
}

const PLAYER: u64 = 0x1000;
const CLASS: u64 = 0x2000;
const UPGRADE: Option<StatsHandle> = StatsHandle::from_raw(0x3000);

impl Fake {
    fn new() -> Fake {
        let class = EeUnitsUnitClassFields {
            mUnitType: 7,
            mAttack: 10,
            mHitPoints: 100,
            mTechnology: 55,
            ..Default::default()
        };
        let upgrade = EeUnitsUnitClassUpgradeFields { mAttack: 12.0, mMaxHitPoints: 100, ..Default::default() };
        Fake { class: Box::new(class), upgrade: Box::new(upgrade), upgrade_slot: UPGRADE, ..Default::default() }
    }
}
impl EventEffects for Fake {
    fn loading(&mut self) -> bool {
        false
    }
    fn player(&mut self, _index: i32) -> u64 {
        PLAYER
    }
    fn player_id(&mut self, _player: u64) -> u32 {
        2
    }
    fn current_player(&mut self) -> u64 {
        PLAYER
    }
    fn class_info(&mut self, _index: u32) -> Option<EventClass> {
        Some(EventClass { handle: CLASS, unit_type: self.class.mUnitType })
    }
    fn upgrade(&mut self, player: u64, index: usize) -> Option<StatsHandle> {
        self.upgrades.push((player, index));
        self.upgrade_slot
    }
    fn unit_state(&mut self, unit: u64) -> EventUnit {
        self.unit_reads.push(unit);
        let (hp, complex, next) = self.units.get(&unit).copied().unwrap_or_default();
        EventUnit {
            id: (unit & 0xff) as u32,
            next,
            class: self.group_class,
            complex: if complex { unit + 1 } else { 0 },
            view: EeTechUnitView {
                unit_type: 7,
                hit_points: hp as i32,
                flags: EE_TECH_UNIT_ON_TILE
                    | if Some(unit) == self.carried { EE_TECH_UNIT_CARRIED } else { 0 }
                    | if complex { EE_TECH_UNIT_BUILT | EE_TECH_UNIT_COMPLEX } else { 0 },
                flight_time: 0,
            },
        }
    }
    fn first_unit(&mut self, _player: u64) -> u64 {
        self.units.keys().next().copied().unwrap_or_default()
    }
    fn unit_handles(&mut self, player: u64) -> Vec<u64> {
        let mut units = Vec::new();
        let mut u = self.first_unit(player);
        while u != 0 {
            units.push(u);
            u = self.units.get(&u).map_or(0, |record| record.2);
        }
        units
    }
    fn pending(&mut self, _player: u64, index: usize) -> Option<u64> {
        self.pending.get(index).copied()
    }
    fn tree_node(&mut self, _player: u64, _technology: i32) -> Option<TechNodeId> {
        self.node
    }
    fn node_class(&mut self, _node: TechNodeId) -> u32 {
        0
    }
    fn conversion_source(&mut self, _player: u64, _source: ConversionSource) -> Option<(u32, bool)> {
        None
    }
    fn research(&mut self, _node: TechNodeId) -> i32 {
        0
    }
    fn tree_media(&mut self, _player: u64, _media: i32) {}
    fn media_target(
        &mut self,
        _player: u64,
        _effect: &EeScenarioEvEffect,
        _id: i32,
    ) -> Option<(EventClass, StatsHandle)> {
        None
    }
    fn make_area_effects(&mut self, _unit: u64) {}
    fn sight(&mut self, unit: u64, on: bool) {
        self.sight.push((unit, on))
    }
    fn set_flight(&mut self, _unit: u64, _value: i32) {}
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        self.hp.push((unit, value))
    }
    fn set_button(&mut self, node: TechNodeId, button: u32) {
        self.buttons.push((node, button))
    }
    fn button(&mut self, _index: u32) -> Option<NonZeroUsize> {
        NonZeroUsize::new(self.button)
    }
    fn class_media(&mut self, target: ClassTarget, slot: MediaSlot, value: NonZeroUsize) {
        self.media.push((target.player, target.unit_type, slot, value.get()))
    }
    fn group_starts_with(&mut self, _player: u64, _index: usize, class: u64) -> bool {
        self.group_first != 0 && self.group_class == class
    }
    fn refresh_group(&mut self, group: usize) {
        self.groups.push(group)
    }
    fn background(&mut self) {}
    fn model(&mut self, _index: u32) -> Option<NonZeroUsize> {
        None
    }
    fn upgrade_model(&mut self, _upgrade: StatsHandle) -> u64 {
        0
    }
    fn swap_graphic(&mut self, _unit: u64, _old: u64, _model: NonZeroUsize) {}
    fn sound(&mut self, _index: i32) -> Option<NonZeroUsize> {
        None
    }
    fn play(&mut self, _sound: NonZeroUsize) {}
    fn obsolete(&mut self, _player: u64, _technology: i32) {}
    fn prerequisite(&mut self, _player: u64, _technology: i32, _id: i32) {}
    fn change_max_hp(&mut self, upgrade: Option<StatsHandle>, base: i32, values: &EeTechEffectValues) -> (u32, i32) {
        change_max_hp(upgrade.map(|_| self.upgrade.as_mut()), base, 1., values)
    }
    fn replace_queued(&mut self, player: u64, class: u64, technology: i32) {
        self.queued.push((player, class, technology))
    }
    fn replace_unit(&mut self, request: crate::units::uu_body::Replacement) -> u64 {
        self.replaced.push((request.unit, request.player as i32, request.class));
        self.replacement
    }
}

impl EvHost for Fake {
    fn capturing(&mut self) -> bool {
        self.capture
    }
    fn record(&self, tag: u32) -> Record {
        Record::for_recording(tag, Default::default())
    }
    fn commit(&mut self, record: &Record) {
        self.records.push(record.clone());
        if let Some(row) = self.next_event.take() {
            self.events[0] = row;
        }
    }
    fn unit_step(&mut self, unit: EventUnit, applies: bool, value: i32) {
        self.steps.push((unit.id, applies, value));
    }
    fn unit_walk(&mut self, record: WalkRecord) {
        self.walks.push(record.fields());
    }
    fn rescale(&mut self, what: i32, unit: u32, value: i32, _old: u32, _new: i32, _amount: f32) {
        self.rescales.push((what, unit, value));
    }
    fn units_of_type(&mut self, _unit_type: i32, _index: i32) -> Vec<u64> {
        self.of_type.clone()
    }
    fn event_step(&mut self, event: i32, index: usize) -> (usize, Option<EventStep>) {
        let Some(row) = self.events.get(event as usize) else { return (0, None) };
        (
            row.len(),
            row.get(index).map(|&id| EventStep {
                key: id as u32,
                effect: self.effects.get(id as u32 as usize).copied(),
                enabled: self.enabled,
            }),
        )
    }
    fn classes_in_set(&mut self, set: u32) -> Vec<u64> {
        self.class_sets.get(&set).cloned().unwrap_or_default()
    }
    fn class_fields(&mut self, class: u64) -> EeUnitsUnitClassFields {
        self.visited_classes.push(class);
        *self.class
    }
    type Records = Self;
    fn edit_records<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> R {
        edit(self)
    }
}
impl EventEdits for Fake {
    fn player_fields(&mut self, _player: u64) -> Option<&mut EeUnitsPlayerFields> {
        self.player_edits += 1;
        Some(&mut self.player)
    }

    fn advance_conversion(&mut self, walk: &mut ConversionWalk) -> Option<(u64, EventUnit)> {
        if walk.start.take().is_some() {
            walk.class = CLASS;
        }
        if let Some(unit) = walk.restore.take() {
            self.restored.push((unit, self.unit_reads.len()));
        }
        walk.units.next().map(|u| (u, self.unit_state(u)))
    }
    fn convert_levels(&mut self, source: ClassTarget, to: u32) -> (u64, i32) {
        let destination = self.upgrade(source.player, to as usize);
        let origin = self.upgrade(source.player, source.unit_type as usize);
        self.copies.push((origin, destination));
        (CLASS, self.class.mTechnology)
    }

    fn fields(&mut self, upgrade: Option<StatsHandle>) -> Option<&mut EeUnitsUnitClassUpgradeFields> {
        upgrade.map(|_| self.upgrade.as_mut())
    }
    fn class_upgrade(&mut self, target: ClassTarget) -> Option<StatsHandle> {
        if target.unit_type < 10 {
            self.upgrade(target.player, target.unit_type as usize)
        } else {
            None
        }
    }
    fn set_range(&mut self, _upgrade: Option<StatsHandle>, _value: f32) {}
    fn set_velocity(&mut self, _upgrade: Option<StatsHandle>, _value: f32) {}
    fn unit_types_in_set(&mut self, set: u32) -> Vec<u32> {
        self.paths.push(set);
        self.path_members.clone()
    }
    fn set_name(&mut self, upgrade: Option<StatsHandle>, id: f32) {
        self.names.push((upgrade, id));
    }
}

fn effect(kind: i32, attribute: i32) -> EeScenarioEvEffect {
    EeScenarioEvEffect { mKind: kind, mAttribute: attribute, mUnitClass: 3, mUnitSet: -1, ..Default::default() }
}

#[test]
fn the_effect_record_is_the_dbeffects_row() {
    assert_eq!(std::mem::size_of::<EeScenarioEvEffect>(), 88);
    assert_eq!(std::mem::offset_of!(EeScenarioEvEffect, mRunOnLoad), 0x44);
    let mut raw = [0u8; 88];
    raw[8..12].copy_from_slice(&1.5f32.to_le_bytes());
    raw[20..24].copy_from_slice(&42i32.to_le_bytes());
    raw[32..36].copy_from_slice(&2i32.to_le_bytes());
    raw[68] = 1;
    raw[70..72].copy_from_slice(&0x1234u16.to_le_bytes());
    raw[84..88].copy_from_slice(&(-7i32).to_le_bytes());
    let decoded = EeScenarioEvEffect::from_le_bytes(&raw);
    assert_eq!(decoded.mValue, 1.5);
    assert_eq!(decoded.mUnitClass, 42);
    assert_eq!(decoded.mKind, 2);
    assert_eq!(decoded.mRunOnLoad, 1);
    assert_eq!(decoded.mUnused4, 0x1234);
    assert_eq!(decoded.mUnused8, -7);
}

#[test]
fn the_upgrade_block_zeroes_the_media_counts() {
    let f = EeUnitsUnitClassUpgradeFields { mMediaCount: 5, mButtonLoadCount: 6, mAttack: 2.0, ..Default::default() };
    let b = upgrade_bytes(&f);
    let size = 228usize; // C ABI offset of mIsInitialized (30*f32 + 26*i32/u32 + 4*bool)
    assert_eq!(b.len(), size + 4);
    assert_eq!(u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize, size);
    // mMediaCount and mButtonLoadCount sit at C ABI offsets 208 and 212 (after 30 f32 + 22 i32)
    let media = 4 + (30 + 22) * 4;
    assert!(b[media..media + 8].iter().all(|&x| x == 0));
    // mAttack is the 22nd f32 (index 21)
    let attack = 4 + 21 * 4;
    assert_eq!(&b[attack..attack + 4], &2.0f32.to_le_bytes());
    // Changing media counts does not change the serialized bytes
    assert_eq!(b, upgrade_bytes(&EeUnitsUnitClassUpgradeFields { mAttack: 2.0, ..Default::default() }));
}

#[test]
fn an_attack_effect_changes_the_upgrade_and_records_evat_then_evrn() {
    let mut h = Fake::new();
    h.effects = vec![effect(9, 0), EeScenarioEvEffect { mOffset: 3.0, ..effect(2, 1) }];
    h.events = vec![vec![1]];
    h.capture = true;
    assert_eq!(trigger(&mut h, 0, 4, 77, 0, 0), 0);
    assert_eq!(h.upgrade.mAttack, 15.0); // the upgrade's 12 plus the offset
    let tags: Vec<u32> = h.records.iter().map(|r| r.tag).collect();
    assert_eq!(tags, vec![tag(b"EVAT"), tag(b"EVAT"), tag(b"EVRN")]);
    // the class record: 1, effect 1, type 7, the block before and after, the result 0 between them
    let class = &h.records[0].data;
    assert_eq!(&class[0..12], &[1, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0]);
    // the call record: 0, effect 1, attribute 1, the player index 4, the player block (id 2, bonus 0, fee 0, flag
    // 0), the class count, the result, the player block again
    let call = &h.records[1].data;
    let words: Vec<i32> = call.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
    assert_eq!(words, vec![0, 1, 1, 4, 2, 0, 0, 0, 1, 0, 2, 0, 0, 0]);
    let run: Vec<i32> = h.records[2].data.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
    assert_eq!(run, vec![1, 2, 1, 4, 77, -1, 0, 0]);
}

#[test]
fn a_missing_upgrade_records_both_empty_blocks_without_mutating_stats() {
    let mut h = Fake::new();
    h.upgrade_slot = None;
    h.effects = vec![EeScenarioEvEffect { mOffset: 3.0, ..effect(2, 1) }];
    h.events = vec![vec![0]];
    h.capture = true;
    assert_eq!(trigger(&mut h, 0, 4, 77, 0, 0), 0);
    assert_eq!(h.upgrade.mAttack, 12.0);
    let tags: Vec<_> = h.records.iter().map(|r| r.tag).collect();
    assert_eq!(tags, [tag(b"EVAT"), tag(b"EVAT"), tag(b"EVRN")]);
    // Class, effect, unit type, empty before, status, empty after.
    let expected: Vec<_> = [1i32, 0, 7, 0, 0, 0].into_iter().flat_map(i32::to_le_bytes).collect();
    assert_eq!(h.records[0].data, expected);
}

#[test]
fn tribute_fee_capture_contains_both_sides_of_one_player_edit() {
    let mut h = Fake::new();
    h.capture = true;
    h.player.mPopulationLimitBonus = 7;
    h.player.mTributeFee = 0.5;
    h.player.mBB44 = true;
    h.effects = vec![EeScenarioEvEffect { mFactor: 0.25, ..effect(2, 38) }];
    h.events = vec![vec![0]];
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 0);
    assert_eq!(h.player_edits, 1);
    assert_eq!(h.records[0].tag, tag(b"EVAT"));
    let words = [0, 0, 38, 2, 2, 7, 0.5f32.to_bits(), 1, 0, 0, 2, 7, 0.25f32.to_bits(), 1];
    let expected: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    assert_eq!(h.records[0].data, expected);
    assert_eq!(h.records[1].tag, tag(b"EVRN"));
}

#[test]
fn without_capture_no_record_and_the_player_attributes_apply_once() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mFactor: 0.25, ..effect(2, 38) }];
    h.events = vec![vec![0]];
    trigger(&mut h, 0, 1, 0, PLAYER, 0);
    assert_eq!(h.player.mTributeFee, 0.25);
    assert!(h.records.is_empty());
    assert!(h.upgrades.is_empty());
}

#[test]
fn a_bad_event_or_effect_runs_nothing() {
    let mut h = Fake::new();
    h.events = vec![vec![5]];
    assert_eq!(trigger(&mut h, -1, 0, 0, 0, 0), 0);
    assert_eq!(trigger(&mut h, 3, 0, 0, 0, 0), 0);
    assert_eq!(trigger(&mut h, 0, 0, 0, 0, 0), 9); // effect 5 is not in the table
}

#[test]
fn tree_events_resolve_staged_players_and_reject_stale_units() {
    let mut world = crate::World::new();
    let tree = world.tech_mut().new_tree();
    world.tech_mut().tree_fields_mut(tree).mPlayerIndex = 5;
    let actor = EventActor::from_tree(&world, tree, None);
    assert_eq!((actor.player_index, actor.player, actor.unit), (5, 0, 0));
    let mut player = Box::new(crate::world::Player::new());
    player.rts.mPlayerID = 2;
    let player = world.register_unplaced_player(player);
    world.tech_mut().tree_fields_mut(tree).mPlayer =
        crate::units::player_objects::HumanPlayerHandle::from_raw(player as usize);
    let (id, handle) = world.units_mut().insert(Box::new(crate::world::unit::Unit::new(false)), false);
    let actor = EventActor::from_tree(&world, tree, Some(id));
    assert_eq!((actor.player_index, actor.player, actor.unit), (2, player, handle));
    world.units_mut().remove(id);
    world.units_mut().insert(Box::new(crate::world::unit::Unit::new(false)), false);
    assert_eq!(EventActor::from_tree(&world, tree, Some(id)).unit, 0);
}

#[test]
fn conversion_uses_live_class_links_even_for_unplaced_players_and_stale_slots() {
    use crate::world::{Player, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let id = crate::ids::ClassId::new(0);
    let mut class = UnitClass::new();
    class.fields.mTechnology = 203;
    let class_handle = world.unit_classes_mut().insert(id, class);
    let handle = world.register_upgrade(UnitClassUpgrade::new(Some(id)));
    let mut player = Box::new(Player::new());
    player.objects.upgrades = vec![handle, handle];
    let player = world.register_unplaced_player(player);
    let source = ClassTarget { player, unit_type: 0 };
    assert_eq!(world.convert_levels(source, 1), (class_handle, 203));
    assert_eq!(world.convert_levels(source, 2), (class_handle, 0));
    assert_eq!(world.convert_levels(ClassTarget { player, unit_type: 2 }, 0), (0, 203));
    let _removed = world.remove_upgrade(handle);
    assert_eq!(world.convert_levels(source, 1), (0, 0));
}

#[test]
fn only_kind_three_research_resolves_the_original_unit_type() {
    use crate::units::player::PlayerQuery;
    let mut world = crate::World::new();
    let slot = crate::ids::PlayerId::new(1).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    let store = world.tech_mut();
    let tree = store.new_tree();
    let epoch = store.new_node(true);
    let data = store.new_data();
    store.data_mut(data).unwrap().fields.mID = 0;
    store.fields_mut(epoch).mData = Some(data);
    store.tree_fields_mut(tree).epochs_mut().push(epoch);
    player.objects.mTechnologies = Some(tree);
    world.set_player(slot, player);
    let handle = world.player_handle(slot);
    let mut class = crate::world::UnitClass::new();
    class.fields.mUnitType = 42;
    let class_id = crate::ids::ClassId::new(2);
    world.unit_classes_mut().insert(class_id, class);
    let mut unit = Box::new(crate::world::unit::Unit::new(false));
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
    unit.unit.mUnitClass = Some(class_id);
    let (_, unit) = world.units_mut().insert(unit, false);
    let source = || ConversionSource { technology: 0, unit, set: 0 };
    world.tech_mut().data_mut(data).unwrap().fields.mKind = 2;
    assert_eq!(source().read(&world, handle), None);
    world.tech_mut().data_mut(data).unwrap().fields.mKind = 3;
    assert_eq!(source().read(&world, handle), Some((42, false)));
}

#[test]
fn single_conversions_delay_research_and_mass_conversions_move_queued_improvements() {
    use crate::world::{Player, UnitClass};
    let mut world = crate::World::new();
    let mut class = UnitClass::new();
    class.fields.mTechnology = 0;
    let handle = world.unit_classes_mut().insert(crate::ids::ClassId::new(2), class);
    let store = world.tech_mut();
    let tree = store.new_tree();
    let epoch = store.new_node(true);
    let data = store.new_data();
    store.data_mut(data).unwrap().fields.mID = 0;
    store.fields_mut(epoch).mData = Some(data);
    store.fields_mut(epoch).mResearchDelay = i32::MAX;
    store.tree_fields_mut(tree).mEpochs = Some(Box::new(vec![epoch]));
    let mut p = Box::new(Player::new());
    p.objects.mTechnologies = Some(tree);
    *p.fields.mQueued.entry(1) = (4.0, vec![7, 8]);
    let player = world.register_unplaced_player(p);
    let source = ClassTarget { player, unit_type: 1 };
    let single = effects::conversion(true, true, true, 0);
    assert_eq!(prepare_conversion(&mut world, source, 2, single), handle);
    assert_eq!(world.tech().fields(epoch).mResearchDelay, i32::MIN);
    assert_eq!(world.player_by_handle(player).unwrap().fields.mQueued.first_improvement(1), 7);
    let mass = effects::conversion(false, false, true, 0);
    assert_eq!(prepare_conversion(&mut world, source, 2, mass), handle);
    assert_eq!(world.tech().fields(epoch).mResearchDelay, i32::MIN);
    let source = ClassTarget { player, unit_type: 2 };
    assert_eq!(prepare_conversion(&mut world, source, 3, mass), 0);
    let queue = &world.player_by_handle(player).unwrap().fields.mQueued;
    assert_eq!(queue.map.len(), 1);
    assert_eq!(queue.map[&3], (4.0, vec![7, 8]));
}

#[test]
fn max_hit_points_rescale_the_units_then_the_pending_ones() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mOffset: 100.0, ..effect(2, 6) }];
    h.events = vec![vec![0]];
    h.pending.push(0x20);
    h.units.insert(0x20, (25, true, 0));
    h.units.insert(0x10, (50, true, 0));
    h.capture = true;
    trigger(&mut h, 0, 1, 0, PLAYER, 0);
    assert_eq!(h.upgrade.mMaxHitPoints, 200);
    assert_eq!(h.hp, [(0x10, 100), (0x20, 50)]);
    assert_eq!(h.rescales, [(0, 0x10, 50), (0, 0x20, 25)]);
    assert_eq!(h.walks.iter().map(|w| w[0]).collect::<Vec<_>>(), vec![2, 3]);
    assert_eq!(h.walks[0][3..], [100, 200]);
}

#[test]
fn line_of_sight_turns_sight_off_changes_it_and_on_again() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mValue: 9.0, ..effect(2, 4) }];
    h.events = vec![vec![0]];
    h.units.insert(0x10, (50, false, 0));
    trigger(&mut h, 0, 1, 0, PLAYER, 0);
    assert_eq!(h.sight, [(0x10, false), (0x10, true)]);
    assert_eq!(h.upgrade.mLineOfSight, 9.0);
}

#[test]
fn event_edits_use_the_owned_class_and_projectile_and_preserve_the_last_name() {
    use crate::world::{UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let own = crate::ids::ClassId::new(0);
    let projectile = crate::ids::ClassId::new(1);
    let mut class = UnitClass::new();
    class.fields.mMaxVelocity = 4.;
    class.fields.mAcceleration = 6.;
    class.links.mProjectileClass = Some(projectile);
    world.unit_classes_mut().insert(own, class);
    let mut shot = UnitClass::new();
    shot.fields.mAcceleration = 2.;
    world.unit_classes_mut().insert(projectile, shot);
    let handle = world.register_upgrade(UnitClassUpgrade::new(Some(own)));
    let slot = StatsHandle::from_u64(handle);
    world.set_velocity(slot, 2.);
    world.set_range(slot, 8.);
    let fields = world.fields(slot).unwrap();
    assert_eq!(fields.mAcceleration, 3.);
    assert_eq!(fields.mRange, 8.);
    assert!((fields.mLaunchSpeed - 4.).abs() < 0.0001);
    world.scenario_ev_text = b"Remembered\0".to_vec();
    let missing = (0..=u16::MAX).find(|&id| ee_base::util::strings::resource_string(id).is_none()).unwrap();
    world.set_name(slot, f32::from(missing));
    assert_eq!(world.upgrade(handle).unwrap().name().bytes(), b"Remembered");
    world.remove_upgrade(handle);
    world.set_range(slot, 12.);
    assert!(world.fields(slot).is_none());
}

#[test]
fn terrain_changes_the_mask_and_walks_the_set() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mValue: 1.0, mTerrainType: 3, mUnitSet: 4, ..effect(2, 42) }];
    h.events = vec![vec![0]];
    trigger(&mut h, 0, 1, 0, PLAYER, 0);
    assert_eq!(h.upgrade.mTerrainMask as u32, effects::terrain_mask(0, 3, true));
    assert_eq!(h.paths, [4]);
    // Visit every member in order, skipping missing upgrades without stopping.
    h.path_members = vec![2, 12, 1];
    h.upgrades.clear();
    h.effects[0].mValue = 2.0;
    trigger(&mut h, 0, 1, 0, PLAYER, 0);
    assert_eq!(h.paths, [4, 4]);
    assert_eq!(h.upgrades, [(PLAYER, 7), (PLAYER, 2), (PLAYER, 1)]);
    // A nonzero value enables the class, but set members require exactly 1.0.
    assert_eq!(h.upgrade.mTerrainMask, 0);
}

#[test]
fn the_button_refreshes_the_local_players_groups_of_the_class() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mButton: 4, mTechnology: 9, ..effect(1, 0) }];
    h.events = vec![vec![0]];
    let node = TechNodeId::from_parts(0x50, 0x8000_0001);
    h.node = Some(node);
    h.button = 0x60;
    h.group_first = 0x10;
    h.group_class = CLASS;
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 0);
    assert_eq!(h.buttons, [(node, 4)]);
    assert_eq!(h.media, [(PLAYER, 7, MediaSlot::Button, 0x60)]);
    assert_eq!(h.groups, (1..=20).collect::<Vec<_>>());
    h.button = 0;
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 9);
    h.node = None;
    h.button = 0x60;
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 9);
    assert_eq!(h.buttons.len(), 1);
    assert_eq!(h.media.len(), 1);
    assert_eq!(h.groups.len(), 20);
}

#[test]
fn a_conversion_of_every_unit_copies_the_levels_and_replaces_them() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mNewUnitClass: 5, ..effect(19, 0) }];
    h.events = vec![vec![0]];
    h.enabled = true;
    h.replacement = 0x99;
    h.units.insert(0x10, (50, true, 0));
    h.capture = true;
    h.of_type = vec![0x10];
    assert_eq!(trigger(&mut h, 0, 1, 0, 0, 0), 0);
    assert_eq!(h.unit_reads, [0x10]);
    assert_eq!(h.steps, [(0x10, true, 0)]);
    assert_eq!(h.copies, [(UPGRADE, UPGRADE)]);
    assert_eq!(h.queued, [(PLAYER, CLASS, 55)]);
    assert_eq!(h.replaced, [(0x10, 1, CLASS)]);
    assert_eq!(h.walks, vec![[7, 0, 3, 0, 5]]);
    h.of_type.clear();
    h.walks.clear();
    assert_eq!(trigger(&mut h, 0, 1, 0, 0, 0), 3);
    assert_eq!(h.walks, vec![[7, 0, 3, 4, 5]]);
}

#[test]
fn conversion_restores_the_last_replacement_before_the_next_read_and_at_the_end() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mNewUnitClass: 5, ..effect(19, 0) }];
    h.events = vec![vec![0]];
    h.enabled = true;
    h.capture = true;
    h.replacement = 0x99;
    h.carried = Some(0x12);
    h.of_type = vec![0x10, 0x11, 0x12, 0x13];
    for id in [0x10, 0x12, 0x13] {
        h.units.insert(id, (50, true, 0));
    }
    assert_eq!(trigger(&mut h, 0, 1, 0x413, 0, 0), 0);
    assert_eq!(h.unit_reads, h.of_type);
    assert_eq!(h.replaced, [(0x10, 1, CLASS), (0x13, 1, CLASS)]);
    // A dead unit skips the write. A carried unit keeps the previous replacement.
    assert_eq!(h.restored, [(0x99, 1), (0x99, 3), (0x99, 4)]);
    assert_eq!(h.steps, [(0x10, true, 0), (0x11, false, 0), (0x12, false, 1), (0x13, true, 1)]);
    assert_eq!(h.walks, [[7, 0, 3, 8, 5]]);
}

#[derive(Default)]
struct File {
    opened: bool,
    length: Option<u32>,
    numbers: std::collections::VecDeque<(u32, i32)>,
    blocks: std::collections::VecDeque<(Vec<u8>, i32)>,
}

impl EventFile for File {
    fn open_read(&mut self) {
        assert!(!self.opened);
        self.opened = true;
    }
    fn length_or(&self, fallback: u32) -> u32 {
        assert!(self.opened);
        self.length.unwrap_or(fallback)
    }
    fn number(&mut self) -> (u32, i32) {
        self.numbers.pop_front().unwrap()
    }
    fn block(&mut self, out: &mut [u8]) -> i32 {
        let (data, status) = self.blocks.pop_front().unwrap();
        out.copy_from_slice(&data);
        status
    }
}

#[test]
fn event_databases_keep_length_fallback_empty_rows_and_last_read_status() {
    let mut effects = File { length: Some(216), blocks: [(vec![0; 176], 9)].into(), ..Default::default() };
    let mut events = File {
        numbers: [(7, 0), (0, 4), (8, 0), (0, 5)].into(),
        blocks: [(vec![0; 100], 1), (vec![0; 100], 2)].into(),
        ..Default::default()
    };
    let (table, status) = EvTable::load(&mut events, &mut effects);
    assert_eq!(status, 5);
    assert_eq!(table.effects.len(), 2);
    assert_eq!(table.events.len(), 2);
    let ev = table.event_by_id(1).unwrap();
    assert_eq!((ev.mID, ev.mNumEffects), (8, 0));
    assert!(ev.effects.is_empty());
    assert!(table.event_by_id(-1).is_none() && table.event_by_id(2).is_none());
}

#[test]
fn event_block_reads_keep_the_file_status_and_little_endian_record_order() {
    let mut data = vec![0; 176];
    data[96..100].copy_from_slice(&1.25_f32.to_le_bytes());
    let mut effects = File { length: Some(176), blocks: [(data, 8)].into(), ..Default::default() };
    let mut events = File {
        length: Some(116),
        numbers: [(7, 0), (2, 3)].into(),
        blocks: [(vec![0; 100], 0), (vec![1, 0, 0, 0, 255, 255, 255, 255], 7)].into(),
        ..Default::default()
    };
    let (table, status) = EvTable::load(&mut events, &mut effects);
    assert_eq!(status, 7);
    let row = table.event_by_id(0).unwrap();
    assert_eq!((row.mID, row.mNumEffects), (7, 2));
    assert_eq!(row.effects, [1, -1]);
    assert_eq!(table.effect_by_index(0).unwrap().mValue, 0.);
    assert_eq!(table.effect_by_index(1).unwrap().mValue, 1.25);
    assert!(table.effect_by_index(2).is_none());
    let (count, first) = table.event_step(0, Some(0), None);
    let _paused = table.suppress();
    let second = table.event_step(0, Some(1), None).1.unwrap();
    assert_eq!(count, 2);
    assert!(first.unwrap().enabled);
    assert_eq!(first.unwrap().effect.unwrap().mValue, 1.25);
    assert!(!second.enabled);
    assert_eq!(second.key, u32::MAX);
    assert!(second.effect.is_none());
    assert!(table.event_step(0, Some(2), None).1.is_none());
    // The tech walk's fallback only applies to an absent slot, never an invalid key.
    assert!(table.event_step(0, Some(1), Some(1)).1.unwrap().effect.is_none());
    assert_eq!(table.event_step(0, Some(2), Some(1)).1.unwrap().effect.unwrap().mValue, 1.25);
    assert_eq!(table.event_step(0, None, None).0, 2);
}

#[test]
fn attribute_uses_the_set_snapshot_in_order_and_skips_empty_sets() {
    let mut h = Fake::new();
    h.effects = vec![EeScenarioEvEffect { mOffset: 3.0, mUnitClass: -1, mUnitSet: 4, ..effect(2, 1) }];
    h.events = vec![vec![0]];
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 0);
    assert!(h.visited_classes.is_empty());
    assert_eq!(h.upgrade.mAttack, 12.0);
    h.class_sets.insert(4, vec![CLASS + 2, CLASS]);
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 0);
    assert_eq!(h.visited_classes, [CLASS + 2, CLASS]);
    assert_eq!(h.upgrade.mAttack, 18.0);
}

#[test]
fn event_dispatch_resolves_the_next_slot_after_callbacks_but_keeps_the_original_bound() {
    let mut h = Fake::new();
    h.capture = true;
    h.enabled = true;
    h.effects = vec![effect(7, 0)];
    h.events = vec![vec![0, 0]];
    h.next_event = Some(vec![0, -1, 0]);
    assert_eq!(trigger(&mut h, 0, 1, 0, PLAYER, 0), 9);
    assert_eq!(h.records.len(), 2);
    assert_eq!(&h.records[1].data[..4], &u32::MAX.to_le_bytes());
}

#[test]
fn absent_research_slot_releases_the_event_gate_on_early_return() {
    fn first_slot(world: &mut crate::World) -> Option<EventStep> {
        let _paused = world.tech().events.suppress();
        let slot = world.tech().events.event_step(0, Some(0), None).1?;
        assert!(!slot.enabled);
        Some(slot)
    }
    let mut world = crate::World::new();
    assert!(first_slot(&mut world).is_none());
    assert!(world.tech().events.enabled());
    world.tech_mut().events.events.push(EeScenarioEvent { mNumEffects: 1, effects: vec![0], ..Default::default() });
    assert!(first_slot(&mut world).is_some());
    assert!(world.tech().events.enabled());
}

#[test]
fn event_suppression_is_local_to_the_world() {
    let mut first = crate::World::new();
    let second = crate::World::new();
    assert!(first.tech().events.enabled());
    let paused = first.tech().events.suppress();
    assert!(!first.tech().events.enabled());
    assert!(second.tech().events.enabled());
    {
        let _inner = first.tech().events.suppress();
        assert!(!first.tech().events.enabled());
    }
    assert!(!first.tech().events.enabled());
    let mut replacement = EvTable::default();
    replacement.events.push(EeScenarioEvent { mID: 88, ..Default::default() });
    replacement.install_in(first.tech_mut());
    first.clear();
    assert_eq!(first.tech().events.event_by_id(0).unwrap().mID, 88);
    assert!(!first.tech().events.enabled());
    drop(paused);
    assert!(first.tech().events.enabled());
    assert!(second.tech().events.event_by_id(0).is_none());
}

#[test]
fn event_media_uses_the_class_type_slot_and_requires_a_player_tree() {
    use crate::units::player::PlayerQuery;
    use crate::world::{Player, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let id = crate::ids::ClassId::new(0);
    let mut class = UnitClass::new();
    class.fields.mUnitType = 2;
    let class_handle = world.unit_classes_mut().insert(id, class);
    let upgrade = world.register_upgrade(UnitClassUpgrade::new(Some(id)));
    let slot = crate::ids::PlayerId::new(1).unwrap();
    let mut player = Box::new(Player::new());
    player.objects.upgrades = vec![0, 0, upgrade];
    world.set_player(slot, player);
    let handle = world.player_handle(slot);
    let effect = EeScenarioEvEffect { mUnitClass: 0, mKind: 6, ..Default::default() };
    let target = || MediaTarget { effect: &effect, id: 1000 };
    assert!(target().read(&world, handle).is_none());
    let tree = world.tech_mut().new_tree();
    world.player_mut(slot).unwrap().objects.mTechnologies = Some(tree);
    let (event_class, stats) = target().read(&world, handle).unwrap();
    assert_eq!(event_class.handle, class_handle);
    assert_eq!(Some(stats), StatsHandle::from_u64(upgrade));
    world.player_mut(slot).unwrap().objects.upgrades[2] = 0;
    assert!(target().read(&world, handle).is_none());
}
