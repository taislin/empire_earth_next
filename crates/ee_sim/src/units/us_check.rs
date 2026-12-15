//! Compare live player lists, the unit chain, diplomacy and update order
//! with the store. Emit USCK and report divergence.

use crate::app::capture::Divergence;
use crate::app::capture_record::Record;
use crate::units::players::PlayerRecord;
use crate::units::store::{EeUnitRecord, EeUnitStoreCheck};
use crate::units::us_fill::Roster;

/// "USCK", as `EE_COMBAT_TAG` builds it (the first letter in the low byte)
pub const USCK: u32 = u32::from_le_bytes(*b"USCK");

/// The base unit contributes zero, and the complex unit contributes the
/// record portions of flags 1 and 2. Neither flag visits goals or effects.
fn checksum_parts(world: &crate::World, u: &crate::world::unit::Unit) -> [u32; 2] {
    if u.rts.mObjectKind.mValue >= crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
        crate::units::cu_life::record_checksums(3, |q| q.get(world, u.as_handle()))
    } else {
        [0; 2]
    }
}

/// The AI trace follows the link owned by each unit itself, independently
/// of the tile-node field checked by the store diagnostic below.
pub(crate) fn chain_hash(world: &crate::World) -> (u32, u32) {
    let mut current = crate::units::placement::first_in(world.units()) as u64;
    let (mut count, mut sum) = (0u32, 0u32);
    while let Some(u) = world.units().get_by_handle(current) {
        let [tile, physics] = checksum_parts(world, u);
        sum = sum.wrapping_add(tile).wrapping_add(physics);
        count = count.wrapping_add(1);
        current = u.tile_node.map_or(0, |link| link.next as u64);
    }
    (count, sum)
}

fn chain_entry(world: &crate::World, u: &crate::world::unit::Unit) -> (u32, [u32; 2], u64) {
    let flags = checksum_parts(world, u);
    let next = crate::units::us_fill::tile_link(world.units(), u).map_or(0, |l| l.next as u64);
    (u.rts.mUnitID, flags, next)
}

struct OrderCheck {
    first_difference: u32,
    stored_count: u32,
    new_peak: Option<u32>,
}

/// The world's objects and the store's checks.
trait UsHost {
    fn roster(&mut self, slot: usize) -> Option<Roster>;
    fn live_record(&mut self, unit: u64, list: Option<(u32, u64)>) -> (EeUnitRecord, u64);
    fn chain_first(&mut self) -> u64;
    fn chain_entry(&mut self, unit: u64) -> (u32, [u32; 2], u64);
    fn update_order(&mut self) -> Vec<u32>;
    /// Compare the listed records and collect the next group under the same borrow.
    fn store_check(&mut self, objects: &[EeUnitRecord]) -> (EeUnitStoreCheck, Vec<u64>);
    /// `ee_units_store_check_unlisted`
    fn store_check_unlisted(&mut self, objects: &[EeUnitRecord], check: &mut EeUnitStoreCheck) -> u32;
    /// `ee_units_store_check_on_map`
    fn store_check_on_map(&mut self, chain: &[(u32, u64)]) -> u32;
    /// Both store checksums in a single traversal.
    fn store_checksum_flags(&mut self) -> (u64, u64);
    /// `ee_units_player_check`
    fn player_check(&mut self, players: &[(u64, PlayerRecord)]) -> u32;
    fn order_check(&mut self, ids: &[u32]) -> OrderCheck;
}

/// The capture writer and the diagnostic clock may enter the simulation again.
trait Output {
    fn tick(&mut self) -> u32;
    /// the USCK record
    fn begin(&self, tag: u32) -> Record;
    fn record(&mut self, r: &Record);
}

struct Report {
    listed: u64,
    check: EeUnitStoreCheck,
    unrecorded: Option<u32>,
}

/// Compare all unit and player records against one consistent simulation snapshot.
fn inspect(h: &mut impl UsHost) -> Report {
    let mut players = Vec::new();
    let mut objects = Vec::new();
    for i in 0..crate::units::players::EE_UNITS_PLAYER_COUNT {
        let Some(list) = h.roster(i) else { continue };
        players.push((list.player, PlayerRecord { id: list.owner, enemies: list.enemies }));
        let mut unit = list.first;
        while unit != 0 {
            let (record, next) = h.live_record(unit, Some((list.owner, list.player)));
            objects.push(record);
            unit = next;
        }
    }
    let listed = objects.len() as u64;
    let (mut check, unlisted) = h.store_check(&objects);
    // the unlisted units' records (the shots, a scenario's path points) against their objects; a difference counts
    // like a field's (the compared count stays the listed units', so the USCK record is unchanged while there is none)
    let records: Vec<EeUnitRecord> = unlisted.iter().map(|&u| h.live_record(u, None).0).collect();
    let unlisted_bad = h.store_check_unlisted(&records, &mut check);
    if unlisted_bad != 0 {
        eprintln!("EE-UNIT-STORE: {} of the {} unlisted units differ from the store", unlisted_bad, unlisted.len());
        check.mismatches = check.mismatches.wrapping_add(unlisted_bad);
    }
    // the world's unit chain (the out-of-sync checksum's walk) against the records' on-the-map flags, and the
    // checksum's flags 1 and 2 over it (EEComplexUnit::GetChecksum) against the store's sums; a mismatch counts like a
    // field's
    let mut chain = Vec::new();
    let mut flag1: u32 = 0;
    let mut flag2: u32 = 0;
    let mut unit = h.chain_first();
    while unit != 0 {
        let (id, flags, next) = h.chain_entry(unit);
        chain.push((id, unit));
        flag1 = flag1.wrapping_add(flags[0]);
        flag2 = flag2.wrapping_add(flags[1]);
        unit = next;
    }
    let off_map = h.store_check_on_map(&chain);
    let (store1, store2) = h.store_checksum_flags();
    let (store1, store2) = (store1 as u32, store2 as u32);
    if off_map != 0 || store1 != flag1 || store2 != flag2 {
        eprintln!(
            "EE-UNIT-STORE: the unit chain ({} units) and the store's on-the-map records differ: {}; flag 1 {:08x} over \
             the chain, {:08x} over the store; flag 2 {:08x}, {:08x}",
            chain.len(),
            off_map,
            flag1,
            store1,
            flag2,
            store2
        );
        check.mismatches = check.mismatches.wrapping_add(if off_map != 0 { off_map } else { 1 });
    }
    // the world's players' diplomacy tables (players.rs); a difference counts like a field's
    let differ = h.player_check(&players);
    if differ != 0 {
        eprintln!("EE-UNIT-STORE: {} of the {} players' diplomacy tables differ from the store", differ, players.len());
        check.mismatches = check.mismatches.wrapping_add(differ);
    }
    // the stepped units' deque against the Rust list (order.rs), in order; a difference counts like a field's
    let order_ids = h.update_order();
    let OrderCheck { first_difference: order_at, stored_count: rust_count, new_peak: unrecorded } =
        h.order_check(&order_ids);
    if order_at != 0 {
        eprintln!(
            "EE-UNIT-STORE: the stepped units ({}) and the Rust list ({}) differ at index {}",
            order_ids.len(),
            rust_count,
            order_at - 1
        );
        check.mismatches = check.mismatches.wrapping_add(1);
    }
    Report { listed, check, unrecorded }
}

impl Report {
    /// Commit the capture before stopping on divergence. No World borrow crosses this boundary.
    fn publish(self, h: &mut impl Output, at: u64) -> Result<u64, Divergence> {
        let Self { listed, check, unrecorded } = self;
        if let Some(unrecorded) = unrecorded {
            let tick = h.tick();
            eprintln!(
                "EE-UNIT-ORDER: {} stepped units without a store record at {} (tick {})",
                unrecorded, at as u32, tick
            );
        }
        let mut record = h.begin(USCK);
        record.u32(at as u32);
        record.u32(check.compared);
        record.u32(check.mismatches);
        h.record(&record);
        if check.mismatches != 0 {
            eprintln!(
                "EE-UNIT-STORE: {} of {} units differ from the store ({} records) at {}: first id 0x{:08x} field {}",
                check.mismatches, check.compared, check.records, at as u32, check.first_id, check.first_field
            );
            return Err(Divergence::UnitStore);
        }
        Ok(listed)
    }
}

impl UsHost for crate::World {
    fn roster(&mut self, slot: usize) -> Option<Roster> {
        self.player(crate::ids::PlayerId::from_index(slot)?).map(Roster::read)
    }
    fn live_record(&mut self, unit: u64, list: Option<(u32, u64)>) -> (EeUnitRecord, u64) {
        crate::units::us_fill::checked_record(self, unit, list)
    }
    fn chain_first(&mut self) -> u64 {
        crate::units::placement::first_in(self.units()) as u64
    }
    fn chain_entry(&mut self, unit: u64) -> (u32, [u32; 2], u64) {
        self.units().get_by_handle(unit).map(|u| chain_entry(self, u)).unwrap_or_default()
    }
    fn update_order(&mut self) -> Vec<u32> {
        crate::app::active_ffi::active_list_in(self, crate::app::active::StepList::Update)
    }
    fn store_check(&mut self, objects: &[EeUnitRecord]) -> (EeUnitStoreCheck, Vec<u64>) {
        self.with_unit_store_ctx(|s, _| (s.check(objects), s.unlisted_objects()))
    }
    fn store_check_unlisted(&mut self, objects: &[EeUnitRecord], check: &mut EeUnitStoreCheck) -> u32 {
        self.with_unit_store_ctx(|s, _| s.check_unlisted(objects, check))
    }
    fn store_check_on_map(&mut self, chain: &[(u32, u64)]) -> u32 {
        self.unit_store.check_on_map(chain)
    }
    fn store_checksum_flags(&mut self) -> (u64, u64) {
        self.with_unit_store_ctx(|s, _| s.checksums())
    }
    fn player_check(&mut self, players: &[(u64, PlayerRecord)]) -> u32 {
        self.unit_players.check(players)
    }
    fn order_check(&mut self, ids: &[u32]) -> OrderCheck {
        let first_difference = self.update_order.check(ids);
        let missing = self.update_order.ids().iter().filter(|&&id| !self.unit_store.contains(id)).count();
        OrderCheck {
            first_difference,
            stored_count: self.update_order.len() as u32,
            new_peak: self.unit_diagnostics.new_peak(missing as u32),
        }
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;

    struct Capture {
        tick: u32,
        recording: std::sync::Arc<crate::app::capture::Recording>,
    }

    impl Output for Capture {
        fn tick(&mut self) -> u32 {
            self.tick
        }
        fn begin(&self, tag: u32) -> Record {
            Record::for_recording(tag, self.recording.clone())
        }
        fn record(&mut self, r: &Record) {
            r.commit();
        }
    }

    /// At tick boundaries capture both checks. Input messages only need USCK,
    /// including messages whose numeric type happens to be zero.
    pub fn check_store(
        world: &mut crate::World,
        at: u64,
        tick: Option<u32>,
    ) -> impl FnOnce() -> Result<(), Divergence> {
        let report = inspect(world);
        let view = tick.and_then(|ticks| crate::world::check::tick_record(world, ticks));
        let observed = report.unrecorded.and_then(|_| world.shared.clock.snapshot()).map_or(0, |p| p.mNumTicksDone);
        let mut capture = Capture { tick: observed, recording: world.shared.recording.clone() };
        move || {
            report.publish(&mut capture, at)?;
            if let Some(record) = view {
                record.commit();
            }
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "us_check_tests.rs"]
mod tests;
