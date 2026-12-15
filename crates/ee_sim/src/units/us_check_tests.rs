use super::*;

/// A world of one player (handle 104, id 1) with units 11, 12 listed, the chain 11 -> 12, every checksum 3; the store
/// agrees unless told otherwise.
#[derive(Default)]
struct Mock {
    filled: Vec<(u64, u32, u64)>,
    records: Vec<Record>,
    off_map: u32,
    store_flags: (u64, u64),
}

impl UsHost for Mock {
    fn roster(&mut self, slot: usize) -> Option<Roster> {
        let mut enemies = [0; 17];
        enemies[0] = 9;
        (slot == 1).then_some(Roster { player: 104, owner: 1, first: 11, enemies })
    }
    fn live_record(&mut self, unit: u64, list: Option<(u32, u64)>) -> (EeUnitRecord, u64) {
        let (owner, player) = list.unwrap();
        self.filled.push((unit, owner, player));
        (EeUnitRecord { id: unit as u32, ..Default::default() }, if unit == 11 { 12 } else { 0 })
    }
    fn chain_first(&mut self) -> u64 {
        11
    }
    fn chain_entry(&mut self, unit: u64) -> (u32, [u32; 2], u64) {
        (unit as u32, [3, 3], if unit == 11 { 12 } else { 0 })
    }
    fn update_order(&mut self) -> Vec<u32> {
        vec![11, 12]
    }
    fn store_check(&mut self, objects: &[EeUnitRecord]) -> (EeUnitStoreCheck, Vec<u64>) {
        (EeUnitStoreCheck { compared: objects.len() as u32, ..Default::default() }, vec![])
    }
    fn store_check_unlisted(&mut self, _objects: &[EeUnitRecord], _check: &mut EeUnitStoreCheck) -> u32 {
        0
    }
    fn store_check_on_map(&mut self, chain: &[(u32, u64)]) -> u32 {
        assert_eq!(chain, &[(11, 11), (12, 12)]);
        self.off_map
    }
    fn store_checksum_flags(&mut self) -> (u64, u64) {
        self.store_flags
    }
    fn player_check(&mut self, players: &[(u64, PlayerRecord)]) -> u32 {
        assert_eq!(players.len(), 1);
        let (handle, player) = players[0];
        assert_eq!((handle, player.id, player.enemies.len(), player.enemies[0]), (104, 1, 17, 9));
        0
    }
    fn order_check(&mut self, ids: &[u32]) -> OrderCheck {
        assert_eq!(ids, &[11, 12]);
        OrderCheck { first_difference: 0, stored_count: 2, new_peak: None }
    }
}
impl Output for Mock {
    fn tick(&mut self) -> u32 {
        0
    }
    fn begin(&self, tag: u32) -> Record {
        Record::for_recording(tag, Default::default())
    }
    fn record(&mut self, r: &Record) {
        self.records.push(r.clone());
    }
}

#[test]
fn the_usck_tag_is_the_combat_tags_order() {
    assert_eq!(USCK, 0x4b43_5355);
}

#[test]
fn a_consistent_world_records_usck_and_goes_on() {
    let mut h = Mock { store_flags: (6, 6), ..Default::default() };
    assert_eq!(inspect(&mut h).publish(&mut h, 7), Ok(2));
    assert_eq!(h.filled, vec![(11, 1, 104), (12, 1, 104)]);
    assert_eq!(h.records.len(), 1);
    assert_eq!(h.records[0].tag, USCK);
    assert_eq!(h.records[0].data, [7u32, 2, 0].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
}

#[test]
fn a_checksum_difference_is_returned_after_recording() {
    let mut h = Mock { store_flags: (6, 5), ..Default::default() };
    assert_eq!(inspect(&mut h).publish(&mut h, 1), Err(Divergence::UnitStore));
    assert_eq!(h.records[0].data[8], 1);
    assert_eq!(h.records.len(), 1);
}

#[test]
fn chain_checksums_wrap_separately_and_use_the_linked_complex_record() {
    use crate::world::unit::Unit;
    let mut w = crate::World::new();
    let (id, _) = w.units_mut().insert(Box::new(Unit::new(true)), false);
    let linked = w.units_mut().get_mut(id).unwrap();
    linked.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    linked.complex.mTimesUpdated = u32::MAX;
    linked.complex.mHeight = -0.0;
    for i in 0..3 {
        linked.physical_model.location.m[i][3] = f32::from_bits((i + 1) as u32);
    }
    let (parent, _) = w.units_mut().insert(Box::new(Unit::new(false)), false);
    let u = w.units_mut().get_mut(parent).unwrap();
    u.unit.mComplexUnit = Some(id);
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.rts.mUnitID = 73;
    u.rts.mTileX = 5;
    u.rts.mTileY = 1;
    u.unit.mHitPoints = -7;
    u.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(parent.to_raw());
    u.tile_node = Some(crate::world::unit::RtsUnitLink { prev: 1, next: 8 });
    assert_eq!(chain_entry(&w, w.units().get(parent).unwrap()), (73, [u32::MAX, 0x8000_0005], 8));
    // AI reads the owned link, even with a null tile-node field.
    w.units_mut().chain_first = Some(parent);
    w.units_mut().get_mut(parent).unwrap().rts.mTileNode = None;
    assert_eq!(chain_hash(&w), (1, 0x8000_0004));
    w.units_mut().get_mut(parent).unwrap().rts.mTileNode = crate::ids::TileNodeHandle::from_u64(parent.to_raw());
    w.units_mut().get_mut(parent).unwrap().rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
    assert_eq!(chain_entry(&w, w.units().get(parent).unwrap()), (73, [0; 2], 8));
}

#[test]
fn inspection_uses_only_the_supplied_world_and_checks_its_diplomacy() {
    let mut w = crate::World::new();
    let mut other = crate::World::new();
    let id = crate::ids::PlayerId::new(1).unwrap();
    let mut p = Box::new(crate::world::player::Player::new());
    p.rts.mPlayerID = 1;
    p.saved.mEnemies[2] = 1;
    let handle = p.as_handle();
    w.set_player(id, p);
    assert_eq!(inspect(&mut w).check.mismatches, 1);
    crate::units::us_fill::publish_player(&mut w, handle);
    assert_eq!(inspect(&mut w).check.mismatches, 0);
    w.player_mut(id).unwrap().saved.mEnemies[2] = 0;
    assert_eq!(inspect(&mut w).check.mismatches, 1);
    crate::units::us_fill::publish_player(&mut w, handle);
    assert_eq!(inspect(&mut w).check.mismatches, 0);
    assert_eq!(inspect(&mut other).check.mismatches, 0);
}
