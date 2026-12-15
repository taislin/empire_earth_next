//! The unit store, stage one (RUST_PLAN R5b.4 leaf 5): each unit's plain state as a Rust record, readable by id
//! without a call into C++ (`include/ee/EEUnitStore.h`).
//!
//! A record lives while its unit is in a player's list: inserted by `RTSPlayer::InsertUnit` (seeded whole from the
//! object), removed by `RTSPlayer::RemoveKilledUnits`, a player's records dropped by `RTSPlayer::Reset`. That is
//! the domain of `RTSPlayer::GetUnit` / `gWorld.GetUnit`. Between, every read refreshes the record from its object
//! ([`StoreCtx::get`]): the plain members from the Rust records the unit classes derive from (round 26), the pointer
//! members' derived values from the members at their places in the object (round 27; the world's layout,
//! [`crate::world::game_hooks`], since the world views' lane); only
//! the location and the on-map flag are still reported by set_location and set_on_map; the stats object (`mStats`) is read in place too
//! (round 28).
//!
//! Determinism: the game only looks records up by id. The map is a `BTreeMap` (no hash order); the walks
//! (`clear_player`, `check`) are in id order and observe nothing the game reads. A write is a plain store of the
//! C++ value (the `long`s as 64-bit values): no float operation, no random draw.

use std::collections::BTreeMap;

/// The class flags: `mIsWall`, `mIsProjectile`, `mIsParatrooperBomber`, `mIsMelee`.
pub const EE_UNIT_CLASS_WALL: u8 = 1;
pub const EE_UNIT_CLASS_PROJECTILE: u8 = 2;
pub const EE_UNIT_CLASS_PARATROOPER_BOMBER: u8 = 4;
pub const EE_UNIT_CLASS_MELEE: u8 = 8;

/// `EEUnit::mComplexUnit`: NULL, the unit itself, another object (never seen: `Init` sets it to the unit itself,
/// `ResetEEUnit` clears it)
pub const EE_UNIT_COMPLEX_NONE: u8 = 0;
pub const EE_UNIT_COMPLEX_SELF: u8 = 1;
pub const EE_UNIT_COMPLEX_OTHER: u8 = 2;

/// One unit's plain state. Fields an object of its kind does not have (an `RTSUnit`'s hit points, an `EEUnit`'s
/// built flag and goal) are 0 / -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EeUnitRecord {
    /// `RTSUnit::mUnitID`, the key
    pub id: u32,
    /// the player id of the list the unit is in (`RTSPlayer::mPlayerID` at the insert)
    pub owner: u32,
    /// the object's address: a write from an object that is not the one inserted under its id is ignored
    pub object: u64,
    /// the player object whose list holds it (`~RTSPlayer` drops its records by the object: temporary players of
    /// the editor's forms may share an id)
    pub player: u64,
    /// `RTSUnit::mObjectKind` (ee_units' `EE_OBJECT_*`)
    pub object_kind: u8,
    /// `EE_UNIT_COMPLEX_*`
    pub complex: u8,
    /// `RTSUnit::mIsValid`
    pub valid: u8,
    /// `EEComplexUnit::mIsBuilt`
    pub built: u8,
    /// `EEComplexUnit::mGoalState->mKind`, -1 for none
    pub goal_kind: i32,
    /// `EEUnit::mHitPoints`
    pub hit_points: i64,
    /// `RTSUnit::mTileX`, `mTileY`
    pub tile_x: i64,
    pub tile_y: i64,
    /// `EEUnit::mUnitClass->mCategory`, `->mUnitType` (-1: no class)
    pub category: i64,
    pub unit_type: i64,
    /// `EEUnit::mUnitClass->mDomains`, `->IsLandBuilding()` (0: no class)
    pub domains: u8,
    pub land_building: u8,
    /// `EEUnit::mUnitClass->mCanAttackGround` (0: no class)
    pub can_attack_ground: u8,
    /// `EEComplexUnit::mIsCommandable`
    pub commandable: u8,
    /// `EEComplexUnit::mFormationSlot` (an `unsigned long`)
    pub formation_slot: i64,
    /// `EEUnit::mResourceAmount`
    pub resource_amount: i64,
    /// in the world's unit chain
    pub on_map: u8,
    /// `EEComplexUnit::mActiveGroup != NULL`
    pub active_group: u8,
    /// the location's x, y, z and `mHeight` as float bits
    pub location: [u32; 3],
    pub height: u32,
    /// `EEComplexUnit::mTimesUpdated` (an `unsigned long`)
    pub times_updated: i64,
    /// `mCommand ? mCommand->mType : 0` (an `unsigned long`)
    pub command: i64,
    /// `EEComplexUnit::mReloadTimer` (the step's leaves read it: `step`)
    pub reload_timer: i64,
    /// `EEComplexUnit::mTargetSearchTimer` (the step's leaves read it: `step`)
    pub target_search_timer: i64,
    /// `EEComplexUnit::mHealSearchTimer` as float bits (the step's leaves read it: `step`)
    pub heal_search_timer: u32,
    /// `EEComplexUnit::mNextTriggerTime` (the step's leaves read it: `step`)
    pub next_trigger_time: i64,
    /// `EEComplexUnit::mRottingAwayTime` (the step's leaves read it: `step`)
    pub rotting_away_time: i64,
    /// `EEComplexUnit::mPower` (the step's leaves read it: `step`)
    pub power: i64,
    /// `EEComplexUnit::mPowerRegenTimer` (the step's leaves read it: `step`)
    pub power_regen_timer: i64,
    /// `EEComplexUnit::mCamouflageTimer` (the step's leaves read it: `step`)
    pub camouflage_timer: i64,
    /// `EEComplexUnit::mVelocity` as float bits (the physics models' arithmetic reads it: `step`)
    pub velocity: u32,
    /// `EEComplexUnit::mPushVelocityX` as float bits (the physics models' arithmetic reads it: `step`)
    pub push_velocity_x: u32,
    /// `EEComplexUnit::mPushVelocityY` as float bits (the physics models' arithmetic reads it: `step`)
    pub push_velocity_y: u32,
    /// `EEComplexUnit::mRoll` as float bits (the physics models' arithmetic reads it: `step`)
    pub roll: u32,
    /// `EEComplexUnit::mFlightTime`, `mCloaked` (an `unsigned long`), `mIsCloakable`, `mIsCloaked`, `mHerd != NULL`,
    /// `mContainer != NULL` (the combat reads')
    pub flight_time: i64,
    pub cloak_timer: i64,
    pub cloakable: u8,
    pub cloaked: u8,
    pub herd: u8,
    pub container: u8,
    /// the class's `IsCrusader()`, `mIsParatrooperBomber` (0: no class)
    pub crusader: u8,
    pub paratrooper_bomber: u8,
    /// the class's `mFamily` (an `unsigned long`), `mCloakRadius` (0: no class)
    pub family: i64,
    pub cloak_radius: i64,
    /// the class's `GetHealThreshold()` as float bits (0: no class)
    pub heal_threshold: u32,
    /// the class's `EE_UNIT_CLASS_*` flags (0: no class)
    pub class_flags: u8,
    /// `mStats`: the unit's stats object (its player's upgrade of the class; 0: none), the stats table's key
    pub stats: u64,
    /// the active goal's id (`mGoalState->mID`, the saves' goal id; 0: no goal): the goal queues' ids are goals.rs
    pub goal_id: u32,
    /// the twenty-sixth round's: the addresses of the object's Rust records (unit_fields.rs: its
    /// `EeUnitsRtsUnitFields`, `EeUnitsUnitFields`, `EeUnitsComplexUnitFields` base subobjects; 0 for a record its
    /// class does not have). Every read of the store refreshes the mirrored plain values from them ([`StoreCtx::get`]).
    pub rts_fields: u64,
    pub unit_fields: u64,
    pub complex_fields: u64,
}

/// Reads one plain member of a record at `$p` (a raw pointer to the record).
macro_rules! member {
    ($p:expr, $f:ident) => {
        // SAFETY: the caller's pointer names a live record
        unsafe { std::ptr::read_volatile(std::ptr::addr_of!((*$p).$f)) }
    };
}

/// A `bool` member's byte (0 or 1) of a record at `$p`.
macro_rules! flag {
    ($p:expr, $f:ident) => {
        u8::from(member!($p, $f))
    };
}

/// All linked records come from the same world as the stored unit.
#[derive(Clone, Copy)]
struct RecordTables<'a> {
    goals: &'a crate::world::goal::Goals,
    classes: &'a crate::world::unit_class::UnitClassTable,
    scripts: &'a crate::units::script::Scripts,
}

/// Resolve the live fields without re-entering global World access.
pub(super) fn refresh_in(world: &crate::World, r: &mut EeUnitRecord) {
    refresh(r, world.record_tables());
}

/// Refresh mirrored plain values and pointer members. Each record is removed
/// before its object dies, so the stored field addresses are still live.
fn refresh(r: &mut EeUnitRecord, tables: RecordTables<'_>) {
    use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
    if r.rts_fields != 0 {
        let p = r.rts_fields as usize as *const EeUnitsRtsUnitFields;
        r.tile_x = member!(p, mTileX) as i64;
        r.tile_y = member!(p, mTileY) as i64;
        r.valid = flag!(p, mIsValid);
    }
    if r.unit_fields != 0 {
        let p = r.unit_fields as usize as *const EeUnitsUnitFields;
        r.hit_points = member!(p, mHitPoints) as i64;
        r.resource_amount = member!(p, mResourceAmount) as i64;
    }
    if r.complex_fields != 0 {
        let p = r.complex_fields as usize as *const EeUnitsComplexUnitFields;
        r.built = flag!(p, mIsBuilt);
        r.commandable = flag!(p, mIsCommandable);
        r.formation_slot = member!(p, mFormationSlot) as i64;
        r.height = member!(p, mHeight).to_bits();
        r.times_updated = member!(p, mTimesUpdated) as i64;
        r.reload_timer = member!(p, mReloadTimer) as i64;
        r.target_search_timer = member!(p, mTargetSearchTimer) as i64;
        r.heal_search_timer = member!(p, mHealSearchTimer).to_bits();
        r.next_trigger_time = member!(p, mNextTriggerTime) as i64;
        r.rotting_away_time = member!(p, mRottingAwayTime) as i64;
        r.power = member!(p, mPower) as i64;
        r.power_regen_timer = member!(p, mPowerRegenTimer) as i64;
        r.camouflage_timer = member!(p, mCamouflageTimer) as i64;
        r.velocity = member!(p, mVelocity).to_bits();
        r.push_velocity_x = member!(p, mPushVelocityX).to_bits();
        r.push_velocity_y = member!(p, mPushVelocityY).to_bits();
        r.roll = member!(p, mRoll).to_bits();
        r.flight_time = member!(p, mFlightTime) as i64;
        r.cloak_timer = member!(p, mCloaked) as i64;
        r.cloakable = flag!(p, mIsCloakable);
        r.cloaked = flag!(p, mIsCloaked);
    }
    refresh_pointers(r, tables);
}

/// Read class properties directly from the same class slot as the unit.
fn refresh_class(r: &mut EeUnitRecord, class: Option<&crate::world::UnitClass>) {
    let Some(class) = class else {
        r.category = -1;
        r.unit_type = -1;
        r.domains = 0;
        r.land_building = 0;
        r.can_attack_ground = 0;
        r.family = 0;
        r.cloak_radius = 0;
        r.crusader = 0;
        r.paratrooper_bomber = 0;
        r.heal_threshold = 0;
        r.class_flags = 0;
        return;
    };
    let p = &class.fields;
    r.category = p.mCategory as i64;
    let unit_type = p.mUnitType;
    r.unit_type = unit_type as i64;
    r.domains = p.mDomains;
    r.land_building = u8::from(p.mIsLandBuildingClass);
    r.can_attack_ground = u8::from(p.mCanAttackGround);
    r.family = p.mFamily as i64;
    r.cloak_radius = p.mCloakRadius as i64;
    r.crusader = u8::from((CRUSADER_FIRST..=CRUSADER_LAST).contains(&(unit_type as u64)));
    r.paratrooper_bomber = u8::from(p.mIsParatrooperBomber);
    r.heal_threshold = p.mHealThreshold.to_bits();
    let mut flags = 0;
    if p.mIsWall {
        flags |= EE_UNIT_CLASS_WALL;
    }
    if p.mIsProjectile {
        flags |= EE_UNIT_CLASS_PROJECTILE;
    }
    if r.paratrooper_bomber != 0 {
        flags |= EE_UNIT_CLASS_PARATROOPER_BOMBER;
    }
    if p.mIsMelee {
        flags |= EE_UNIT_CLASS_MELEE;
    }
    r.class_flags = flags;
}

/// `EEUnitClass::IsCrusader()`'s unit types (`kUnitTypeInf04ShortSwordCrusader` .. `kUnitTypeCav06KnightCrusader`)
const CRUSADER_FIRST: u64 = 0x2e6;
const CRUSADER_LAST: u64 = 0x2e9;

/// The values derived from the unit's pointer members (the class's, the complex unit, the goal, the command, the
/// group, the container, the herd), read from its `unit_fields` and `complex_fields` records.
fn refresh_pointers(r: &mut EeUnitRecord, tables: RecordTables<'_>) {
    use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsUnitFields};
    if r.unit_fields != 0 {
        let p = r.unit_fields as usize as *const EeUnitsUnitFields;
        let class = member!(p, mUnitClass).and_then(|cid| tables.classes.get(cid));
        refresh_class(r, class);
        r.stats = crate::ids::StatsHandle::opt_u64(member!(p, mStats));
        r.complex = if member!(p, mComplexUnit).is_some() { EE_UNIT_COMPLEX_SELF } else { EE_UNIT_COMPLEX_NONE };
    }
    if r.complex_fields != 0 {
        let p = r.complex_fields as usize as *const EeUnitsComplexUnitFields;
        let goal = member!(p, mGoalState).map_or(0, crate::ids::GoalId::to_raw);
        if goal == 0 {
            r.goal_kind = -1;
            r.goal_id = 0;
        } else {
            let (kind, id) = tables.goals.kind_id(goal);
            r.goal_kind = i32::from(kind);
            r.goal_id = id;
        }
        let command = crate::ids::ActionHandle::opt_u64(member!(p, mCommand));
        r.command = i64::from(crate::units::script::action_kind_in(tables.scripts, command).unwrap_or(0));
        r.active_group = u8::from(member!(p, mActiveGroup).is_some());
        r.herd = u8::from(member!(p, mHerd).is_some());
        r.container = u8::from(member!(p, mContainer).is_some());
    }
}

fn fresh(r: &EeUnitRecord, tables: RecordTables<'_>) -> EeUnitRecord {
    let mut copy = *r;
    refresh(&mut copy, tables);
    copy
}

impl EeUnitRecord {
    /// This record's part of the checksum's flag 2 (`StoreCtx::checksums`).
    pub fn flag2(&self) -> i64 {
        let bits = |b: u32| i64::from(b as i32);
        self.times_updated
            .wrapping_add(i64::from(self.active_group))
            .wrapping_add(self.command)
            .wrapping_add(bits(self.location[0]))
            .wrapping_add(bits(self.location[1]))
            .wrapping_add(bits(self.location[2]))
            .wrapping_add(bits(self.height))
    }

    /// Desync reports use zero for a key mismatch and one-based field numbers
    /// in the original EEUnitStoreFieldID order for the rest.
    pub fn first_difference(&self, other: &EeUnitRecord) -> Option<u32> {
        if self.id != other.id
            || self.owner != other.owner
            || self.rts_fields != other.rts_fields
            || self.unit_fields != other.unit_fields
            || self.complex_fields != other.complex_fields
            || self.object != other.object
            || self.player != other.player
            || self.object_kind != other.object_kind
        {
            return Some(0);
        }
        let same = [
            self.tile_x == other.tile_x,
            self.tile_y == other.tile_y,
            self.valid == other.valid,
            self.hit_points == other.hit_points,
            self.category == other.category,
            self.unit_type == other.unit_type,
            self.complex == other.complex,
            self.built == other.built,
            self.goal_kind == other.goal_kind,
            self.domains == other.domains,
            self.land_building == other.land_building,
            self.commandable == other.commandable,
            self.formation_slot == other.formation_slot,
            self.can_attack_ground == other.can_attack_ground,
            self.resource_amount == other.resource_amount,
            self.on_map == other.on_map,
            self.location[0] == other.location[0],
            self.location[1] == other.location[1],
            self.location[2] == other.location[2],
            self.height == other.height,
            self.times_updated == other.times_updated,
            self.active_group == other.active_group,
            self.command == other.command,
            self.reload_timer == other.reload_timer,
            self.target_search_timer == other.target_search_timer,
            self.heal_search_timer == other.heal_search_timer,
            self.next_trigger_time == other.next_trigger_time,
            self.rotting_away_time == other.rotting_away_time,
            self.power == other.power,
            self.power_regen_timer == other.power_regen_timer,
            self.camouflage_timer == other.camouflage_timer,
            self.velocity == other.velocity,
            self.push_velocity_x == other.push_velocity_x,
            self.push_velocity_y == other.push_velocity_y,
            self.roll == other.roll,
            self.flight_time == other.flight_time,
            self.cloak_timer == other.cloak_timer,
            self.cloakable == other.cloakable,
            self.cloaked == other.cloaked,
            self.herd == other.herd,
            self.container == other.container,
            self.family == other.family,
            self.cloak_radius == other.cloak_radius,
            self.crusader == other.crusader,
            self.paratrooper_bomber == other.paratrooper_bomber,
            self.heal_threshold == other.heal_threshold,
            self.class_flags == other.class_flags,
            self.stats == other.stats,
            self.goal_id == other.goal_id,
        ];
        same.iter().position(|&equal| !equal).map(|index| index as u32 + 1)
    }
}

/// What a decision reads: a unit's record by id. The store implements it; tests use plain maps.
pub trait UnitView {
    fn unit(&mut self, id: u32) -> Option<&EeUnitRecord>;
}

impl UnitView for BTreeMap<u32, EeUnitRecord> {
    fn unit(&mut self, id: u32) -> Option<&EeUnitRecord> {
        self.get(&id)
    }
}

/// The result of a consistency check (`StoreCtx::check`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EeUnitStoreCheck {
    /// the objects compared
    pub compared: u32,
    /// the objects whose record is missing or differs, plus the records no object named
    pub mismatches: u32,
    /// the records in the store
    pub records: u32,
    /// the first mismatch: its id (0xffffffff: none, or a record no object named) and field (`first_difference`;
    /// 0xff: no record)
    pub first_id: u32,
    pub first_field: u32,
}

/// The records by id, and the ids by object (the combat lane's handle-to-record lookup: RUST_PLAN's combat row, store
/// field (3); a handle is the `RTSUnit*`'s address, the record's `object`).
///
/// The fourteenth round's unlisted table: the units of id 0xffffffff have their record by object here, as records by
/// id cannot hold them: the shots (made by `CreateUnit` with no list: `EEUnitStoreInsertUnlisted`, until a list takes
/// one or its destructor) and a scenario's path points (listed, every one of id 0xffffffff: `insert`). The holders'
/// writes reach them by object, `by_object` answers from both tables, and the out-of-sync checksum's flags and the
/// on-map check count those on the map (the chain holds them).
/// The id of a unit that has none (`RTSUnit::Reset`'s 0xffffffff): its record is by object (`Store::unlisted`).
pub const EE_UNIT_ID_UNLISTED: u32 = 0xffff_ffff;

/// A standalone store owns only its indexes. For live units, use [`StoreCtx`]
/// or the `*_in` operations to update the owning World's saved-ID index too.
#[derive(Debug, Default)]
pub struct Store {
    records: BTreeMap<u32, EeUnitRecord>,
    by_object: BTreeMap<u64, u32>,
    unlisted: BTreeMap<u64, EeUnitRecord>,
}

impl Store {
    pub const fn new() -> Self {
        Store { records: BTreeMap::new(), by_object: BTreeMap::new(), unlisted: BTreeMap::new() }
    }

    /// Drops the object index's entry of a record leaving the store (only when it names that record).
    fn unindex(&mut self, record: &EeUnitRecord) {
        if self.by_object.get(&record.object) == Some(&record.id) {
            self.by_object.remove(&record.object);
        }
    }

    fn insert_record(&mut self, record: EeUnitRecord) -> Option<(crate::ids::SavedUnitId, u64)> {
        // a unit of no id (a scenario's path points: listed, every one of id 0xffffffff) lives by object
        if record.id == EE_UNIT_ID_UNLISTED {
            self.unlisted.insert(record.object, record);
            return None;
        }
        // listed now: out of the unlisted table
        self.unlisted.remove(&record.object);
        if let Some(old) = self.records.insert(record.id, record) {
            if old.object != record.object {
                self.unindex(&old);
            }
        }
        self.by_object.insert(record.object, record.id);
        Some((crate::ids::SavedUnitId::new(record.id), record.object))
    }

    fn sync_saved_id(
        units: &mut crate::world::unit::Units,
        saved: crate::ids::SavedUnitId,
        object: u64,
        register: bool,
    ) {
        if let Some(uid) = units.id_of_handle(object) {
            if register {
                units.register_saved_id(saved, uid);
            } else {
                units.unregister_saved_id(saved, uid);
            }
        }
    }

    /// [`insert`](Self::insert) operating directly on `w`.
    pub fn insert_in(&mut self, w: &mut crate::World, record: EeUnitRecord) {
        if let Some((saved, object)) = self.insert_record(record) {
            Self::sync_saved_id(w.units_mut(), saved, object, true);
        }
    }

    /// A unit entering a player's list: its record replaces any under its id (an object's address names the newest
    /// record made of it).
    pub fn insert(&mut self, record: EeUnitRecord) {
        self.insert_record(record);
    }

    fn remove_record(&mut self, id: u32, object: u64) -> (bool, Option<crate::ids::SavedUnitId>) {
        if self.records.get(&id).is_some_and(|r| r.object == object) {
            if let Some(old) = self.records.remove(&id) {
                self.unindex(&old);
            }
            let saved = (id != EE_UNIT_ID_UNLISTED).then(|| crate::ids::SavedUnitId::new(id));
            (true, saved)
        } else {
            (self.unlisted.remove(&object).is_some(), None)
        }
    }

    /// [`remove`](Self::remove) operating directly on `w`.
    pub fn remove_in(&mut self, w: &mut crate::World, id: u32, object: u64) -> bool {
        let (removed, saved) = self.remove_record(id, object);
        if let Some(saved) = saved {
            Self::sync_saved_id(w.units_mut(), saved, object, false);
        }
        removed
    }

    /// A unit leaving its player's list; only the record of that object (else the object's unlisted record: its
    /// destructor). True when there was one.
    pub fn remove(&mut self, id: u32, object: u64) -> bool {
        self.remove_record(id, object).0
    }

    /// A unit made out of every list: its record by object (replacing any of that object).
    pub fn insert_unlisted(&mut self, record: EeUnitRecord) {
        self.unlisted.insert(record.object, record);
    }

    /// The unlisted records' objects, in address order (TEST ONLY: the USCK check fills them from the objects).
    pub fn unlisted_objects(&self) -> Vec<u64> {
        self.unlisted.keys().copied().collect()
    }

    pub fn unlisted_len(&self) -> usize {
        self.unlisted.len()
    }

    fn clear_player_records(&mut self, player: u64) -> (usize, Vec<EeUnitRecord>) {
        let before = self.records.len();
        let gone: Vec<EeUnitRecord> = self.records.values().filter(|r| r.player == player).copied().collect();
        for r in &gone {
            self.records.remove(&r.id);
            self.unindex(r);
        }
        self.unlisted.retain(|_, r| r.player != player);
        (before - self.records.len(), gone)
    }

    /// [`clear_player`](Self::clear_player) operating directly on `w`.
    pub fn clear_player_in(&mut self, w: &mut crate::World, player: u64) -> usize {
        let (removed, gone) = self.clear_player_records(player);
        if !gone.is_empty() {
            let units = w.units_mut();
            for r in &gone {
                Self::sync_saved_id(units, crate::ids::SavedUnitId::new(r.id), r.object, false);
            }
        }
        removed
    }

    /// A player object goes: every record of its list goes. The count removed.
    pub fn clear_player(&mut self, player: u64) -> usize {
        self.clear_player_records(player).0
    }

    fn clear_records(&mut self) -> Vec<(u32, u64)> {
        let gone: Vec<(u32, u64)> = self.records.values().map(|r| (r.id, r.object)).collect();
        self.clear();
        gone
    }

    /// [`clear`](Self::clear) operating directly on `w`.
    pub fn clear_in(&mut self, w: &mut crate::World) {
        let gone = self.clear_records();
        if !gone.is_empty() {
            let units = w.units_mut();
            for (id, object) in gone {
                Self::sync_saved_id(units, crate::ids::SavedUnitId::new(id), object, false);
            }
        }
    }

    /// Everything (the world's teardown).
    pub fn clear(&mut self) {
        self.records.clear();
        self.by_object.clear();
        self.unlisted.clear();
    }

    /// TEST ONLY: the object index against the records: the records it does not name, plus its entries that name
    /// no record of their object. 0: consistent.
    pub fn check_index(&self) -> u32 {
        let unnamed = self.records.values().filter(|r| self.by_object.get(&r.object) != Some(&r.id)).count();
        let stale =
            self.by_object.iter().filter(|(o, id)| self.records.get(id).is_none_or(|r| r.object != **o)).count();
        (unnamed + stale) as u32
    }

    fn record_mut(&mut self, id: u32, object: u64) -> Option<&mut EeUnitRecord> {
        match self.records.get_mut(&id) {
            Some(r) if r.object == object => Some(r),
            _ => self.unlisted.get_mut(&object),
        }
    }

    /// Reflect a tile-chain change only for the object that owns the record.
    pub(crate) fn set_on_map(&mut self, id: u32, object: u64, linked: bool) -> bool {
        let Some(record) = self.record_mut(id, object) else { return false };
        record.on_map = u8::from(linked);
        true
    }

    /// Mirror a physical-model translation in one lookup, preserving all three float bit patterns.
    pub(crate) fn set_location(&mut self, id: u32, object: u64, location: [u32; 3]) -> bool {
        let Some(record) = self.record_mut(id, object) else { return false };
        record.location = location;
        true
    }

    /// The object of the record under `id` (no read of the object: the world views' lookup, `UnitView::of`).
    pub fn object_of(&self, id: u32) -> Option<u64> {
        self.records.get(&id).map(|r| r.object)
    }

    /// Whether a record is under `id` (no read of the object).
    pub fn contains(&self, id: u32) -> bool {
        self.records.contains_key(&id)
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// TEST ONLY: the world's unit chain (its units' ids and objects, in the chain's order) against the records'
    /// on-map flags: the chain's units with no record of that object or one not on the map, plus the records on the
    /// map the chain does not hold. 0: the two domains are the same.
    pub fn check_on_map(&self, chain: &[(u32, u64)]) -> u32 {
        let mut mismatches = 0u32;
        let mut found = 0usize;
        for &(id, object) in chain {
            match self.records.get(&id) {
                Some(r) if r.object == object && r.on_map != 0 => found += 1,
                // a unit on the map in no list (a scenario's path point): its unlisted record by object
                _ if self.unlisted.get(&object).is_some_and(|r| r.on_map != 0) => found += 1,
                _ => mismatches += 1,
            }
        }
        let on_map = self.records.values().chain(self.unlisted.values()).filter(|r| r.on_map != 0).count();
        mismatches + on_map.saturating_sub(found) as u32
    }
}

/// Lookup interface for live unit records.
pub trait StoreLookup {
    fn get(&mut self, id: u32) -> Option<&EeUnitRecord>;
    fn by_object(&mut self, object: u64) -> Option<&EeUnitRecord>;
}

/// Borrowed view of `World::unit_store` alongside `World`'s `goals`, `units`, and `unit_classes` so
/// store refreshes and saved-id syncs never re-enter `with_world`.
pub struct StoreCtx<'a> {
    store: &'a mut Store,
    units: &'a mut crate::world::unit::Units,
    tables: RecordTables<'a>,
}

impl<'a> StoreCtx<'a> {
    pub(crate) fn new(
        store: &'a mut Store,
        goals: &'a crate::world::goal::Goals,
        units: &'a mut crate::world::unit::Units,
        classes: &'a crate::world::unit_class::UnitClassTable,
        scripts: &'a crate::units::script::Scripts,
    ) -> Self {
        Self { store, units, tables: RecordTables { goals, classes, scripts } }
    }

    /// A removed or replaced saved ID must not clear its replacement.
    pub(super) fn remove_stored_unit(&mut self, object: u64) {
        let Some(u) = self.units.get_by_handle(object) else { return };
        if u.rts.mInUnitStore {
            self.remove(u.rts.mUnitID, object);
            if let Some(u) = self.units.get_by_handle_mut(object) {
                u.rts.mInUnitStore = false;
            }
        }
    }

    pub(super) fn sync_map_link(&mut self, object: u64) {
        let u = self.units.get_by_handle(object).expect("live unit");
        if u.rts.mInUnitStore {
            let linked = crate::units::us_fill::tile_link(self.units, u).is_some_and(|link| link.prev != 0);
            self.store.set_on_map(u.rts.mUnitID, object, linked);
        }
    }

    pub fn insert(&mut self, record: EeUnitRecord) {
        if let Some((saved, object)) = self.store.insert_record(record) {
            Store::sync_saved_id(self.units, saved, object, true);
        }
    }

    pub fn remove(&mut self, id: u32, object: u64) -> bool {
        let (removed, saved) = self.store.remove_record(id, object);
        if let Some(saved) = saved {
            Store::sync_saved_id(self.units, saved, object, false);
        }
        removed
    }

    pub fn insert_unlisted(&mut self, record: EeUnitRecord) {
        self.store.insert_unlisted(record);
    }

    pub fn unlisted_objects(&self) -> Vec<u64> {
        self.store.unlisted_objects()
    }

    pub fn clear_player(&mut self, player: u64) -> usize {
        let (removed, gone) = self.store.clear_player_records(player);
        for r in &gone {
            Store::sync_saved_id(self.units, crate::ids::SavedUnitId::new(r.id), r.object, false);
        }
        removed
    }

    pub fn clear(&mut self) {
        let gone = self.store.clear_records();
        for (id, object) in gone {
            Store::sync_saved_id(self.units, crate::ids::SavedUnitId::new(id), object, false);
        }
    }

    pub fn by_object(&mut self, object: u64) -> Option<&EeUnitRecord> {
        let r = match self.store.by_object.get(&object) {
            Some(id) => self.store.records.get_mut(id).filter(|r| r.object == object),
            None => self.store.unlisted.get_mut(&object),
        }?;
        refresh(r, self.tables);
        Some(r)
    }

    pub fn get(&mut self, id: u32) -> Option<&EeUnitRecord> {
        let r = self.store.records.get_mut(&id)?;
        refresh(r, self.tables);
        Some(r)
    }

    pub fn object_of(&self, id: u32) -> Option<u64> {
        self.store.object_of(id)
    }

    pub fn contains(&self, id: u32) -> bool {
        self.store.contains(id)
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    pub fn checksums(&self) -> (u64, u64) {
        self.store.checksums(self.tables)
    }

    pub fn check_on_map(&self, chain: &[(u32, u64)]) -> u32 {
        self.store.check_on_map(chain)
    }

    /// TEST ONLY: `check` with the unlisted records' objects too.
    pub fn check_with_unlisted(&self, objects: &[EeUnitRecord], unlisted: &[EeUnitRecord]) -> EeUnitStoreCheck {
        let mut out = self.check(objects);
        let unlisted_bad = self.check_unlisted(unlisted, &mut out);
        out.mismatches += unlisted_bad;
        out
    }

    pub fn check_unlisted(&self, unlisted: &[EeUnitRecord], out: &mut EeUnitStoreCheck) -> u32 {
        let mut bad = 0u32;
        for o in unlisted {
            let differs = match self.store.unlisted.get(&o.object) {
                Some(r) => fresh(r, self.tables).first_difference(&fresh(o, self.tables)),
                None => Some(0xfd),
            };
            if let Some(f) = differs {
                if out.mismatches == 0 && bad == 0 {
                    out.first_id = o.id;
                    out.first_field = f;
                }
                bad += 1;
            }
        }
        let named = unlisted.iter().filter(|o| self.store.unlisted.contains_key(&o.object)).count();
        bad + (self.store.unlisted.len().saturating_sub(named)) as u32
    }

    pub fn check(&self, objects: &[EeUnitRecord]) -> EeUnitStoreCheck {
        let mut out = EeUnitStoreCheck {
            compared: objects.len() as u32,
            records: self.store.records.len() as u32,
            first_id: u32::MAX,
            first_field: 0,
            ..Default::default()
        };
        let mut named = 0usize;
        for o in objects {
            let field = if o.id == EE_UNIT_ID_UNLISTED {
                match self.store.unlisted.get(&o.object) {
                    Some(r) => fresh(r, self.tables).first_difference(&fresh(o, self.tables)),
                    None => Some(0xff),
                }
            } else {
                match self.store.records.get(&o.id) {
                    Some(r) => {
                        named += 1;
                        fresh(r, self.tables).first_difference(&fresh(o, self.tables))
                    }
                    None => Some(0xff),
                }
            };
            if let Some(f) = field {
                if out.mismatches == 0 {
                    out.first_id = o.id;
                    out.first_field = f;
                }
                out.mismatches += 1;
            }
        }
        if named < self.store.records.len() {
            if out.mismatches == 0 {
                out.first_id = u32::MAX;
                out.first_field = 0xff;
            }
            out.mismatches += (self.store.records.len() - named) as u32;
        }
        let index = self.store.check_index();
        if index != 0 {
            if out.mismatches == 0 {
                out.first_id = u32::MAX;
                out.first_field = 0xfe;
            }
            out.mismatches += index;
        }
        out
    }
}

impl UnitView for StoreCtx<'_> {
    fn unit(&mut self, id: u32) -> Option<&EeUnitRecord> {
        self.get(id)
    }
}

impl StoreLookup for StoreCtx<'_> {
    fn get(&mut self, id: u32) -> Option<&EeUnitRecord> {
        StoreCtx::get(self, id)
    }
    fn by_object(&mut self, object: u64) -> Option<&EeUnitRecord> {
        StoreCtx::by_object(self, object)
    }
}

impl Store {
    /// Each on-map complex unit contributes to both flags at the same instant.
    fn checksums(&self, tables: RecordTables<'_>) -> (u64, u64) {
        self.records
            .values()
            .chain(self.unlisted.values())
            .filter(|r| r.on_map != 0 && r.object_kind == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
            .map(|r| fresh(r, tables))
            .fold((0u64, 0u64), |(first, second), r| {
                let position = r.hit_points.wrapping_add(r.tile_y).wrapping_add(r.tile_x);
                (first.wrapping_add(position as u64), second.wrapping_add(r.flag2() as u64))
            })
    }
}

impl crate::World {
    fn record_tables(&self) -> RecordTables<'_> {
        RecordTables { goals: self.goals(), classes: self.unit_classes(), scripts: &self.scripts }
    }

    /// Refresh a copy against this world's current classes, scripts and goals.
    /// Readers do not need to borrow the mirrored store entries exclusively.
    pub(super) fn unit_record(&self, id: u32) -> Option<EeUnitRecord> {
        self.unit_store.records.get(&id).map(|r| fresh(r, self.record_tables()))
    }

    /// Reject a reused ID before refreshing any fields on the replacement.
    pub(super) fn update_record(&self, id: u32, object: u64) -> Option<EeUnitRecord> {
        let record = self.unit_store.records.get(&id)?;
        (record.object == object).then(|| fresh(record, self.record_tables()))
    }

    /// Store contributions wrap at 32 bits. Flags 8 and 0x20 require a separate
    /// traversal of the live chain, including units absent from this store.
    pub fn checksum_inputs(&self, flags: u32) -> (u32, usize) {
        let sum = if flags & 3 == 0 {
            0
        } else {
            let (first, second) = self.unit_store.checksums(self.record_tables());
            let position = if flags & 1 != 0 { first as u32 } else { 0 };
            position.wrapping_add(if flags & 2 != 0 { second as u32 } else { 0 })
        };
        let head = if flags & (8 | 0x20) != 0 { super::placement::first_in(self.units()) } else { 0 };
        (sum, head)
    }
}

/// Read the current owner of an ID. Update sequences must still check that
/// this is the object they began updating, since callbacks can reuse an ID.
#[cfg(test)]
pub(super) fn live_record(id: u32) -> Option<EeUnitRecord> {
    crate::world::game_hooks::with_world(|world| world.unit_record(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: u32, owner: u32) -> EeUnitRecord {
        EeUnitRecord {
            id,
            owner,
            object: 0x1000 + id as u64,
            player: 0x5000 + owner as u64,
            object_kind: 2,
            complex: EE_UNIT_COMPLEX_SELF,
            valid: 1,
            built: 1,
            goal_kind: -1,
            hit_points: 100,
            tile_x: 5,
            tile_y: 6,
            category: 1,
            unit_type: 42,
            domains: 2,
            land_building: 0,
            can_attack_ground: 1,
            commandable: 1,
            formation_slot: 3,
            resource_amount: 0,
            on_map: 1,
            active_group: 0,
            location: [0; 3],
            height: 0,
            times_updated: 0,
            command: 0,
            reload_timer: 0,
            target_search_timer: 0,
            heal_search_timer: 0,
            next_trigger_time: 0,
            rotting_away_time: 0,
            power: 0,
            power_regen_timer: 0,
            camouflage_timer: 0,
            velocity: 0,
            push_velocity_x: 0,
            push_velocity_y: 0,
            roll: 0,
            ..Default::default()
        }
    }

    #[test]
    fn insert_set_remove() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        s.insert(rec(0x0100_0001, 1));
        let object = 0x1000 + 0x0100_0001;
        s.store.record_mut(0x0100_0001, object).unwrap().hit_points = -3;
        assert!(s.store.set_on_map(0x0100_0001, object, false));
        assert!(!s.store.set_on_map(0x0100_0001, 0x9999, true));
        assert!(!s.store.set_on_map(0x0100_0002, 0, true));
        let record = s.get(0x0100_0001).unwrap();
        assert_eq!((record.hit_points, record.on_map), (-3, 0));
        assert!(!s.remove(0x0100_0001, 0x9999));
        assert!(s.remove(0x0100_0001, 0x1000 + 0x0100_0001));
        assert!(s.is_empty());
    }

    #[test]
    fn every_mismatch_keeps_its_report_number() {
        let mut r = rec(1, 0);
        macro_rules! check {
            ($index:literal, $field:ident $([$axis:literal])?, $value:expr) => {{
                let before = r;
                r.$field $([$axis])? = $value;
                assert_eq!(before.first_difference(&r), Some($index));
            }};
        }
        check!(1, tile_x, -10000i64);
        check!(2, tile_y, 255);
        check!(3, valid, 0);
        check!(4, hit_points, i64::from(i32::MIN));
        check!(5, category, -1);
        check!(6, unit_type, 0xffff_ffff);
        check!(7, complex, EE_UNIT_COMPLEX_NONE);
        check!(8, built, 0);
        check!(9, goal_kind, 15);
        check!(10, domains, 5);
        check!(11, land_building, 1);
        check!(12, commandable, 0);
        check!(13, formation_slot, 0xffff_ffff);
        check!(14, can_attack_ground, 0);
        check!(15, resource_amount, 1500);
        check!(16, on_map, 0);
        check!(17, location[0], 1.5f32.to_bits());
        check!(18, location[1], (-2.0f32).to_bits());
        check!(19, location[2], 3);
        check!(20, height, 4);
        check!(21, times_updated, 0xffff_ffff);
        check!(22, active_group, 1);
        check!(23, command, 5000);
        check!(24, reload_timer, 2500);
        check!(25, target_search_timer, -1);
        check!(26, heal_search_timer, 0.5f32.to_bits());
        check!(27, next_trigger_time, 0xffff_ffff);
        check!(28, rotting_away_time, 9000);
        check!(29, power, 77);
        check!(30, power_regen_timer, 5000);
        check!(31, camouflage_timer, 0x8000_0100);
        check!(32, velocity, 2.5f32.to_bits());
        check!(33, push_velocity_x, (-0.25f32).to_bits());
        check!(34, push_velocity_y, 0.125f32.to_bits());
        check!(35, roll, 0.3f32.to_bits());
        check!(36, flight_time, 30000);
        check!(37, cloak_timer, 0xffff_ffff);
        check!(38, cloakable, 1);
        check!(39, cloaked, 1);
        check!(40, herd, 1);
        check!(41, container, 1);
        check!(42, family, 0x17);
        check!(43, cloak_radius, 6);
        check!(44, crusader, 1);
        check!(45, paratrooper_bomber, 1);
        check!(46, heal_threshold, 0.75f32.to_bits());
        check!(47, class_flags, EE_UNIT_CLASS_WALL | EE_UNIT_CLASS_MELEE);
        check!(48, stats, 0x7ff6_1234_5678);
        check!(49, goal_id, 0x0001_2345);
        assert_eq!(r.tile_x, -10000);
        assert_eq!(r.unit_type, 0xffff_ffff);
        assert_eq!(r.goal_kind, 15);
        assert_eq!((r.domains, r.land_building), (5, 1));
        assert_eq!((r.commandable, r.formation_slot, r.can_attack_ground), (0, 0xffff_ffff, 0));
        let mut k = r;
        k.owner = 3;
        assert_eq!(r.first_difference(&k), Some(0));
        assert_eq!(r.first_difference(&r), None);
    }

    #[test]
    fn unlisted_units_on_the_map_count_in_the_checksum_and_the_chain() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        let listed = EeUnitRecord { on_map: 1, hit_points: 5, tile_x: 2, tile_y: 3, ..rec(0x0100_0001, 1) };
        let point = EeUnitRecord {
            id: u32::MAX,
            object: 0x9000,
            on_map: 1,
            hit_points: 1,
            tile_x: 10,
            tile_y: 20,
            object_kind: crate::units::kinds::EE_OBJECT_COMPLEX_UNIT,
            ..Default::default()
        };
        s.insert(listed);
        assert_eq!(s.check_on_map(&[(listed.id, listed.object)]), 0);
        let before = s.checksums().0;
        s.insert_unlisted(point);
        // the chain holds the path point: found by object; without it in the chain, a record on the map unmatched
        assert_eq!(s.check_on_map(&[(listed.id, listed.object), (u32::MAX, 0x9000)]), 0);
        assert_eq!(s.check_on_map(&[(listed.id, listed.object)]), 1);
        assert_eq!(s.checksums().0, before.wrapping_add(31));
        // off the map (an unlink's report): out of both
        assert!(s.store.set_on_map(u32::MAX, 0x9000, false));
        assert_eq!(s.checksums().0, before);
        assert_eq!(s.check_on_map(&[(listed.id, listed.object)]), 0);
    }

    #[test]
    fn listed_units_of_no_id_live_by_object() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        // three path points of one player's list, all of id 0xffffffff
        let point = |object: u64| EeUnitRecord { id: EE_UNIT_ID_UNLISTED, object, on_map: 1, ..rec(0, 1) };
        for o in [0xa000, 0xb000, 0xc000] {
            s.insert(point(o));
        }
        s.insert(rec(7, 1));
        assert_eq!((s.len(), s.store.unlisted_len()), (1, 3));
        let objects = [point(0xa000), point(0xb000), point(0xc000), rec(7, 1)];
        assert_eq!(s.check(&objects).mismatches, 0);
        assert_eq!(s.check_on_map(&[(u32::MAX, 0xa000), (u32::MAX, 0xb000), (u32::MAX, 0xc000), (7, 0x1007)]), 0);
        // one moved: its record by object follows, the others stay
        s.store.record_mut(u32::MAX, 0xb000).unwrap().tile_x = 44;
        let moved = EeUnitRecord { tile_x: 44, ..point(0xb000) };
        assert_eq!(s.check(&[point(0xa000), moved, point(0xc000), rec(7, 1)]).mismatches, 0);
        assert_eq!(s.check(&objects).mismatches, 1);
        // the list's removal of one
        assert!(s.remove(u32::MAX, 0xa000));
        assert_eq!(s.store.unlisted_len(), 2);
    }

    #[test]
    fn unlisted_units_live_by_object() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        // two shots, both of id 0xffffffff
        let shot = |object: u64| EeUnitRecord { id: u32::MAX, object, player: 0x77, hit_points: 1, ..rec(0, 1) };
        s.insert_unlisted(shot(0x5000));
        s.insert_unlisted(shot(0x6000));
        assert_eq!(s.len(), 0);
        assert_eq!(s.store.unlisted_len(), 2);
        assert_eq!(s.by_object(0x6000).map(|r| r.hit_points), Some(1));
        // a holder's write reaches the object's record, not the other shot's
        s.store.record_mut(u32::MAX, 0x6000).unwrap().hit_points = 0;
        assert_eq!(s.by_object(0x6000).map(|r| r.hit_points), Some(0));
        assert_eq!(s.by_object(0x5000).map(|r| r.hit_points), Some(1));
        assert!(!s.store.set_on_map(u32::MAX, 0x7000, false));
        // the check: equal, then a stale field, a missing record and an unnamed one
        let mut out = EeUnitStoreCheck::default();
        let objects = [*s.by_object(0x5000).unwrap(), *s.by_object(0x6000).unwrap()];
        assert_eq!(s.check_unlisted(&objects, &mut out), 0);
        assert_eq!(s.check_with_unlisted(&[], &objects).mismatches, 0);
        let stale = EeUnitRecord { hit_points: 9, ..objects[0] };
        assert_eq!(s.check_with_unlisted(&[], &[stale, objects[1]]).mismatches, 1);
        assert_eq!(s.check_with_unlisted(&[], &[objects[1]]).mismatches, 1);
        assert_eq!(s.check_with_unlisted(&[], &[objects[0], objects[1], shot(0x9000)]).mismatches, 1);
        // the destructor drops it; a list taking one moves it to the listed records
        assert!(s.remove(u32::MAX, 0x5000));
        assert!(s.by_object(0x5000).is_none());
        s.insert(EeUnitRecord { id: 42, ..shot(0x6000) });
        assert_eq!(s.store.unlisted_len(), 0);
        assert_eq!(s.by_object(0x6000).map(|r| r.id), Some(42));
        // a player's teardown takes its unlisted records too
        s.insert_unlisted(shot(0x8000));
        s.clear_player(0x77);
        assert_eq!(s.store.unlisted_len(), 0);
    }

    #[test]
    fn live_store_syncs_only_its_own_saved_unit_ids() {
        let mut world = crate::World::new();
        let (unit, object) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let record = EeUnitRecord { object, ..rec(42, 3) };
        let saved = crate::ids::SavedUnitId::new(record.id);
        world.with_unit_store_ctx(|store, _| store.insert(record));
        assert_eq!(world.units().id_by_saved(saved), Some(unit));
        let mut detached = Store::new();
        detached.insert(record);
        detached.clear();
        assert_eq!(world.units().id_by_saved(saved), Some(unit));
        world.with_unit_store_ctx(|store, _| assert!(store.remove(record.id, object)));
        assert_eq!(world.units().id_by_saved(saved), None);
        world.with_unit_store_ctx(|store, _| {
            store.insert(record);
            assert_eq!(store.clear_player(record.player), 1);
        });
        assert_eq!(world.units().saved_id_len(), 0);
        world.with_unit_store_ctx(|store, _| {
            store.insert(record);
            store.clear();
        });
        assert_eq!(world.units().saved_id_len(), 0);
    }

    #[test]
    fn combined_checksums_match_independent_wrapping_sums() {
        let mut world = crate::World::new();
        let sums = world.with_unit_store_ctx(|store, _| {
            store.insert(EeUnitRecord { hit_points: i64::MAX, command: -1, ..rec(1, 1) });
            store.insert(EeUnitRecord { on_map: 0, ..rec(2, 1) });
            store.insert(EeUnitRecord { object_kind: 0, ..rec(3, 1) });
            store.insert_unlisted(EeUnitRecord { id: u32::MAX, height: (-0.0f32).to_bits(), ..rec(4, 1) });
            store.checksums()
        });
        let store = &world.unit_store;
        let live = || {
            store
                .records
                .values()
                .chain(store.unlisted.values())
                .filter(|r| r.on_map != 0 && r.object_kind == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
        };
        let first = live()
            .fold(0u64, |sum, r| sum.wrapping_add(r.hit_points.wrapping_add(r.tile_y).wrapping_add(r.tile_x) as u64));
        let second = live().fold(0u64, |sum, r| sum.wrapping_add(r.flag2() as u64));
        assert_eq!(sums, (first, second));
        // With no unit callbacks the group checksum can use this same borrow.
        assert_eq!(world.checksum_inputs(0x240), (0, 0));
        assert_eq!(world.checksum_inputs(0x268), (0, 0));
        let (id, head) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.units_mut().chain_first = Some(id);
        assert_eq!(world.checksum_inputs(0x240), (0, 0));
        assert_eq!(world.checksum_inputs(0x268), (0, head as usize));
        for flags in 0..64 {
            let mut expected = 0u32;
            if flags & 1 != 0 {
                expected = expected.wrapping_add(first as u32);
            }
            if flags & 2 != 0 {
                expected = expected.wrapping_add(second as u32);
            }
            let start = if flags & 0x28 != 0 { head as usize } else { 0 };
            assert_eq!(world.checksum_inputs(flags), (expected, start), "flags={flags}");
        }
    }

    #[test]
    fn model_edits_update_only_the_owning_store_entry_and_keep_xy_height() {
        use crate::units::uc_body::UnitEdit;
        let mut world = crate::World::new();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mInUnitStore = true;
        unit.rts.mUnitID = 42;
        let (id, handle) = world.units_mut().insert(unit, false);
        world.unit_store.insert_record(EeUnitRecord { id: 42, object: handle, ..Default::default() });
        UnitEdit::Position(2., 3., Some(-0.)).apply_in(&mut world, handle).unwrap();
        UnitEdit::Position(5., 6., None).apply_in(&mut world, handle).unwrap();
        let expected = [5f32, 6., -0.].map(f32::to_bits);
        assert_eq!(world.unit_store.records[&42].location, expected);
        assert!(!world.unit_store.set_location(42, handle + 1, [0; 3]));
        let (_, source) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let mut matrix = [[42.; 4]; 4];
        matrix[0][3] = 1.;
        UnitEdit::Transform(matrix).apply_in(&mut world, source).unwrap();
        UnitEdit::CopyTransform(source).apply_in(&mut world, handle).unwrap();
        assert_eq!(world.units().get(id).unwrap().physical_model.location.m, matrix);
        assert_eq!(world.unit_store.records[&42].location, [1f32, 42., 42.].map(f32::to_bits));
        world.units_mut().get_mut(id).unwrap().rts.mInUnitStore = false;
        UnitEdit::CopyTransform(0).apply_in(&mut world, handle).unwrap();
        assert_eq!(world.units().get(id).unwrap().physical_model.location.m, [[0.; 4]; 4]);
        assert_eq!(world.unit_store.records[&42].location, [1f32, 42., 42.].map(f32::to_bits));
        world.units_mut().remove(id).unwrap();
        assert!(UnitEdit::Position(0., 0., None).apply_in(&mut world, handle).is_none());
    }

    #[test]
    fn the_object_index_follows_the_records() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        for i in 0..4 {
            s.insert(rec(i, i % 2));
        }
        assert_eq!(s.by_object(0x1002).map(|r| r.id), Some(2));
        assert!(s.by_object(0x9999).is_none());
        // a new object under an old id: the old object names nothing
        s.insert(EeUnitRecord { object: 0x8000, ..rec(2, 0) });
        assert!(s.by_object(0x1002).is_none());
        assert_eq!(s.by_object(0x8000).map(|r| r.id), Some(2));
        // an object's address reused for another id: it names the newest
        s.insert(EeUnitRecord { object: 0x1001, ..rec(7, 1) });
        assert_eq!(s.by_object(0x1001).map(|r| r.id), Some(7));
        // the stale record of id 1 keeps object 0x1001 but the index names id 7: one unnamed record
        assert_eq!(s.store.check_index(), 1);
        assert!(s.remove(1, 0x1001));
        assert_eq!(s.by_object(0x1001).map(|r| r.id), Some(7));
        assert_eq!(s.store.check_index(), 0);
        assert_eq!(s.clear_player(0x5001), 2);
        assert!(s.by_object(0x1003).is_none() && s.by_object(0x1001).is_none());
        assert_eq!(s.store.check_index(), 0);
        s.clear();
        assert!(s.by_object(0x8000).is_none());
        assert_eq!(s.store.check_index(), 0);
    }

    #[test]
    fn clear_player_keeps_the_others() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        for i in 0..10 {
            s.insert(rec(i, i % 3));
        }
        // another player object with the same id: its records only
        let mut twin = rec(20, 1);
        twin.player = 0x7777;
        s.insert(twin);
        assert_eq!(s.clear_player(0x5001), 3);
        assert_eq!(s.len(), 8);
        assert!((0..10).all(|i| s.get(i).is_none_or(|r| r.owner != 1)));
        assert!(s.get(20).is_some());
        s.clear();
        assert!(s.is_empty());
    }

    #[test]
    fn check_counts_differences_missing_and_stale_records() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        let objects: Vec<_> = (0..5).map(|i| rec(i, 1)).collect();
        for o in &objects {
            s.insert(*o);
        }
        let c = s.check(&objects);
        assert_eq!((c.compared, c.mismatches, c.records, c.first_id), (5, 0, 5, u32::MAX));
        // a field differs
        let mut changed = objects.clone();
        changed[2].built = 0;
        let c = s.check(&changed);
        assert_eq!((c.mismatches, c.first_id, c.first_field), (1, 2, 8));
        // an object without a record
        let mut more = objects.clone();
        more.push(rec(9, 1));
        let c = s.check(&more);
        assert_eq!((c.mismatches, c.first_id, c.first_field), (1, 9, 0xff));
        // a record no object names
        let c = s.check(&objects[..4]);
        assert_eq!((c.mismatches, c.first_id, c.first_field), (1, u32::MAX, 0xff));
    }

    #[test]
    fn the_checksum_flag1_sums_the_complex_units_on_the_map() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        s.insert(EeUnitRecord { hit_points: 100, tile_x: 5, tile_y: 6, ..rec(1, 1) });
        s.insert(EeUnitRecord { hit_points: -3, tile_x: -10000, tile_y: -10000, ..rec(2, 1) });
        // not on the map, not complex: not summed
        s.insert(EeUnitRecord { on_map: 0, hit_points: 7, ..rec(3, 1) });
        s.insert(EeUnitRecord { object_kind: crate::units::kinds::EE_OBJECT_UNIT, hit_points: 9, ..rec(4, 0) });
        let sum = s.checksums().0;
        assert_eq!(sum, (111i64 + (-20003i64)) as u64);
        assert_eq!(sum as u32, (111i32).wrapping_add(-20003) as u32);
        // a wrap in 32 bits gives the same low word
        s.insert(EeUnitRecord { hit_points: i64::from(i32::MAX), tile_x: 1, tile_y: 0, ..rec(5, 1) });
        let low = s.checksums().0 as u32;
        assert_eq!(low, (111i32).wrapping_add(-20003).wrapping_add(i32::MAX).wrapping_add(1) as u32);
    }

    #[test]
    fn the_checksum_flag2_sums_the_complex_units_on_the_map() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        let neg = (-2.0f32).to_bits();
        s.insert(EeUnitRecord {
            times_updated: 3,
            active_group: 1,
            command: 5000,
            location: [1.5f32.to_bits(), neg, 0],
            height: 0.25f32.to_bits(),
            ..rec(1, 1)
        });
        // not on the map, not complex: not summed
        s.insert(EeUnitRecord { on_map: 0, command: 7, ..rec(3, 1) });
        s.insert(EeUnitRecord { object_kind: crate::units::kinds::EE_OBJECT_UNIT, command: 9, ..rec(4, 0) });
        let words = [3i32, 1, 5000, 1.5f32.to_bits() as i32, neg as i32, 0, 0.25f32.to_bits() as i32];
        // the 32-bit sum (Windows' long) is the low word; the 64-bit one sign-extends each int32
        let low = words.iter().fold(0i32, |a, &w| a.wrapping_add(w));
        let wide = words.iter().fold(0i64, |a, &w| a.wrapping_add(i64::from(w)));
        assert_eq!(s.checksums().1 as u32, low as u32);
        assert_eq!(s.checksums().1, wide as u64);
    }

    #[test]
    fn check_on_map_names_both_differences() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        for i in 0..4 {
            s.insert(rec(i, 1));
        }
        s.insert(EeUnitRecord { on_map: 0, ..rec(9, 1) });
        let chain: Vec<_> = (0..4).map(|i| (i, 0x1000 + i as u64)).collect();
        assert_eq!(s.check_on_map(&chain), 0);
        // a record on the map the chain lacks
        assert_eq!(s.check_on_map(&chain[..3]), 1);
        // a chain unit off the map in the store, and one of another object
        let mut more = chain.clone();
        more.push((9, 0x1009));
        assert_eq!(s.check_on_map(&more), 1);
        more[0].1 = 0x7777;
        assert_eq!(s.check_on_map(&more), 3);
        assert_eq!(s.check_on_map(&[]), 4);
    }

    #[test]
    fn the_process_store_is_reachable() {
        // an id no other test of this crate uses (the static is shared by the test binary's threads)
        let id = 0xfd00_0001;
        use crate::world::game_hooks::with_world_mut;
        with_world_mut(|w| w.with_unit_store_ctx(|s, _| s.insert(rec(id, 0xfd))));
        assert_eq!(live_record(id).unwrap().unit_type, 42);
        assert_eq!(with_world_mut(|w| w.with_unit_store_ctx(|s, _| s.clear_player(0x5000 + 0xfd))), 1);
        assert!(live_record(id).is_none());
    }

    #[test]
    fn reads_take_the_plain_values_from_the_object_records() {
        use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
        let mut rts = Box::new(EeUnitsRtsUnitFields { mTileX: 3, mTileY: -4, mIsValid: true, ..Default::default() });
        let mut unit = Box::new(EeUnitsUnitFields { mHitPoints: 7, mResourceAmount: 9, ..Default::default() });
        let mut cx = Box::new(EeUnitsComplexUnitFields {
            mIsBuilt: true,
            mFormationSlot: 0xffff_fff0,
            mHeight: 1.5,
            mCloaked: 12,
            mReloadTimer: -3,
            ..Default::default()
        });
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        let mut r = EeUnitRecord { on_map: 1, ..rec(0x0300_0001, 3) };
        r.rts_fields = std::ptr::addr_of!(*rts) as usize as u64;
        r.unit_fields = std::ptr::addr_of!(*unit) as usize as u64;
        r.complex_fields = std::ptr::addr_of!(*cx) as usize as u64;
        s.insert(r);
        let g = *s.get(0x0300_0001).unwrap();
        assert_eq!((g.tile_x, g.tile_y, g.valid), (3, -4, 1));
        assert_eq!((g.hit_points, g.resource_amount), (7, 9));
        assert_eq!(
            (g.built, g.formation_slot, g.height, g.cloak_timer, g.reload_timer),
            (1, 0xffff_fff0, 1.5f32.to_bits(), 12, -3)
        );
        assert_eq!(s.checksums().0, (7i64 - 4 + 3) as u64);
        // the objects change: the next read has the new values, with no report
        rts.mTileX = 10;
        rts.mIsValid = false;
        unit.mHitPoints = 0;
        cx.mIsCloaked = true;
        cx.mRoll = -0.0;
        cx.mIsBuilt = false;
        let snapshot = world.unit_record(r.id).unwrap();
        assert_eq!((snapshot.tile_x, snapshot.valid, snapshot.hit_points, snapshot.built), (10, 0, 0, 0));
        let (mut s, _) = world.unit_store_parts();
        let g = *s.by_object(r.object).unwrap();
        assert_eq!(
            (g.tile_x, g.valid, g.hit_points, g.cloaked, g.roll, g.built),
            (10, 0, 0, 1, (-0.0f32).to_bits(), 0)
        );
        assert_eq!(s.checksums().0, (10i64 - 4) as u64);
        // a fill of the same object compares equal (USCK)
        assert_eq!(s.check(&[fresh(&r, s.tables)]).mismatches, 0);
        // a record with no object records keeps its values
        s.insert(rec(0x0300_0002, 3));
        assert_eq!(s.get(0x0300_0002).unwrap().hit_points, 100);
    }

    /// a unit's pointer members, a class record, a goal and an action behind them
    #[test]
    fn the_pointer_members_are_read_where_the_layout_says() {
        use crate::units::unit_class_fields::EeUnitsUnitClassFields;
        use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsUnitFields};
        let mut class = crate::world::UnitClass::new();
        class.fields = EeUnitsUnitClassFields {
            mCategory: 6,
            mUnitType: 0x2e7,
            mDomains: 2,
            mIsLandBuildingClass: true,
            mCanAttackGround: true,
            mFamily: 9,
            mCloakRadius: -3,
            mIsParatrooperBomber: true,
            mHealThreshold: 0.5,
            mIsWall: true,
            mIsMelee: true,
            ..Default::default()
        };
        let goal = crate::units::goal_obj::goal_new(11, false);
        crate::units::goal_obj::goal_set_id(goal, 0x1234);
        struct NoFiles;
        impl crate::units::script::ScriptSource for NoFiles {
            fn departure(&self) -> crate::units::script::AircraftDeparture {
                unreachable!("no departure in this script")
            }

            fn read(&mut self, _: &[u8]) -> Option<Vec<u8>> {
                None
            }
        }
        let script = crate::units::script::get_script(b"store_test_script", &mut NoFiles);
        let action = crate::units::script::find_action(script, 5000);
        let base = 0x1000usize;
        let (_class_guard, _) = crate::world::unit_class::install_test_classes(vec![Some(class)]);
        let mut unit = Box::new(EeUnitsUnitFields {
            mUnitClass: Some(crate::ids::ClassId::new(0)),
            mComplexUnit: Some(crate::ids::UnitId::from_parts(1, 1)),
            mStats: crate::ids::StatsHandle::from_raw(0x5000),
            ..Default::default()
        });
        let mut cx = Box::new(EeUnitsComplexUnitFields {
            mActiveGroup: Some(crate::ids::GroupId::from_parts(1, 1)),
            mContainer: None,
            mCommand: crate::ids::ActionHandle::from_raw(action as usize),
            mGoalState: crate::ids::GoalId::from_raw(goal),
            mHerd: crate::ids::HerdHandle::from_raw(0x80),
            ..Default::default()
        });
        let mut r = EeUnitRecord {
            object: base as u64,
            unit_fields: std::ptr::addr_of!(*unit) as usize as u64,
            complex_fields: std::ptr::addr_of!(*cx) as usize as u64,
            ..Default::default()
        };
        crate::world::game_hooks::with_world(|w| refresh_in(w, &mut r));
        assert_eq!((r.category, r.unit_type, r.domains, r.land_building, r.can_attack_ground), (6, 0x2e7, 2, 1, 1));
        assert_eq!((r.family, r.cloak_radius, r.crusader, r.paratrooper_bomber), (9, -3, 1, 1));
        assert_eq!(r.heal_threshold, 0.5f32.to_bits());
        assert_eq!(r.class_flags, EE_UNIT_CLASS_WALL | EE_UNIT_CLASS_PARATROOPER_BOMBER | EE_UNIT_CLASS_MELEE);
        assert_eq!(r.complex, EE_UNIT_COMPLEX_SELF);
        assert_eq!((r.goal_kind, r.goal_id, r.command), (11, 0x1234, 5000));
        assert_eq!((r.active_group, r.container, r.herd), (1, 0, 1));
        assert_eq!(r.stats, 0x5000);
        // no class, no goal, no command, no complex unit
        unit.mUnitClass = None;
        unit.mComplexUnit = None;
        cx.mGoalState = None;
        // The same command handle is unknown in a world without this script.
        refresh_in(&crate::World::new(), &mut r);
        assert_eq!(r.command, 0);
        cx.mCommand = None;
        crate::world::game_hooks::with_world(|w| refresh_in(w, &mut r));
        assert_eq!((r.category, r.unit_type, r.domains, r.class_flags, r.heal_threshold), (-1, -1, 0, 0, 0));
        assert_eq!((r.complex, r.goal_kind, r.goal_id, r.command), (EE_UNIT_COMPLEX_NONE, -1, 0, 0));
        crate::units::goal_obj::dealloc(goal);
    }
}
