//! `RTSUnit`'s and `RTSPlayer`'s list bodies (LLE round 8, from `src/RTS Engine/Units/RTSUnit.cpp` and
//! `src/RTS Engine/Player/RTSPlayer.cpp`): a unit's two lists (its owner's, through `mNext`/`mPrevious`, and the
//! x-sorted tile chain, through its `RTSUnitLink` whose head may be an `RTSDummyUnit`), its life cycle's resets and
//! frees, and the player's unit list, its 128 id buckets, its pending and killed units, its checksum and its units'
//! save order. Simulation code: the oracle's seeds and the saves run every one of them.
//!
//! The classes stay C++ (`ee/RTSUnit.h`, `ee/EEPlayer.h`); their plain members are the ee_sim records the classes
//! derive from (`EeUnitsRtsUnitFields`, `EeUnitsRtsPlayerFields`), read and written in place; the pointers, the
//! links and the buckets through one-statement shims ([`UnitsCpp`]), the virtuals and the unit store by call, in the
//! original's order.

use core::ffi::CStr;

use ee_sim::world::player_fields::EeUnitsRtsPlayerFields;
use ee_sim::world::unit::RtsUnitLink;
use ee_sim::world::unit_fields::EeUnitsRtsUnitFields;

ee_base::cpp_shims! {
    trait UnitsCppShims;
    // a unit
    fn dummy_head(link: usize) -> usize = crate::gamecpp::unit_ai_host::rtsucpp_dummy_head;
    fn head_first_slot(head: usize) -> *mut usize = crate::gamecpp::unit_ai_host::rtsucpp_head_first_slot;
    fn store_linked(unit: usize) = ee_sim::units::unit_calls::shims::store_linked;
    fn store_remove(unit: usize) = ee_sim::units::unit_calls::shims::store_remove;
    fn unregister(unit: usize) = registry::unregister;
    fn map_tile(map: usize, x: i32, y: i32) -> usize = registry::map_tile;
    fn sight_on(unit: usize) = ee_sim::units::unit_calls::shims::sight_on_here;
    fn sight_off(unit: usize) = ee_sim::units::unit_calls::shims::sight_off_here;
    fn unit_reference(unit: usize) = ee_sim::units::unit_calls::shims::reference;
    fn unit_dereference(unit: usize) = ee_sim::units::unit_calls::shims::dereference;
    fn unit_invalidate(unit: usize) = ee_sim::units::unit_calls::shims::invalidate;
    fn unit_repair_pointers(unit: usize, first: u32, second: u32) = ee_sim::units::unit_calls::shims::repair_pointers;
    fn register(unit: usize) = registry::register;
    fn store_insert(unit: usize, id: u32, player: usize) = ffi::player_calls::store_insert;
    // a player
    fn buckets(player: usize) -> *mut EeRtsUnitBucket = ee_sim::units::player_objects::buckets_of;
    fn add_unit_virtual(player: usize, unit: usize, keep_id: bool) = ffi::player_calls::add_unit;
    fn release_pending_virtual(player: usize) = ffi::player_calls::release_pending;
    fn removing_unit(player: usize, unit: usize) = ffi::player_calls::removing_unit;
    fn unit_removed(player: usize, unit: usize) = ffi::player_calls::unit_removed;
    fn removals_done(player: usize) = ffi::player_calls::removals_done;
    fn save_unit(player: usize, unit: usize, major: u32, minor: u32, file: usize) -> i32 = crate::gamecpp::player_hosts::save_unit;
    fn name_checksum(player: usize, checksum: usize) = ffi::player_calls::name_checksum;
    fn checksum_add(checksum: usize, name: &CStr, value: u32) = ffi::player_calls::checksum_add;
    fn write_ulong(file: usize, value: u32) -> i32 = crate::rts::physics::rust::write_ulong;
}

/// `RTSRegisterUnit` and `RTSUnregisterUnit` of a unit (units round 21: were EEComplexUnit.cpp's shims)
#[cfg(not(test))]
mod registry {
    /// `map->GetTile(x, y)` (0 off the map; was EEComplexUnit.cpp's `ee_rtsucpp_map_tile`)
    pub(super) fn map_tile(map: usize, x: i32, y: i32) -> usize {
        crate::gamecpp::map::map_tile(map, i64::from(x), i64::from(y))
    }
    pub(super) fn register(unit: usize) {
        let id = crate::gamecpp::records::with_unit(unit, |u| u.rts.mUnitID);
        if id != super::NO_ID {
            ee_sim::units::ffi::ee_units_register(id, unit as *mut core::ffi::c_void);
        }
    }
    pub(super) fn unregister(unit: usize) {
        let id = crate::gamecpp::records::with_unit(unit, |u| u.rts.mUnitID);
        if id != super::NO_ID {
            ee_sim::units::ffi::ee_units_unregister(id, unit as *mut core::ffi::c_void);
        }
    }
}

/// The C++ shims and a unit's record.
pub trait UnitsCpp: UnitsCppShims {
    /// Reads the unit's `EeUnitsRtsUnitFields` from the `Units` arena; the tests' units are tables.
    fn with_unit_fields<R>(&mut self, unit: usize, f: impl FnOnce(&EeUnitsRtsUnitFields) -> R) -> R {
        crate::gamecpp::records::with_unit(unit, |u| f(&u.rts))
    }
    /// Mutates the unit's `EeUnitsRtsUnitFields` from the `Units` arena; the tests' units are tables.
    fn with_unit_fields_mut<R>(&mut self, unit: usize, f: impl FnOnce(&mut EeUnitsRtsUnitFields) -> R) -> R {
        crate::gamecpp::records::with_unit_mut(unit, |u| f(&mut u.rts))
    }
    /// Resolves a transitional unit handle to its typed [`ee_sim::ids::UnitId`].
    fn unit_id_of(&self, unit: usize) -> Option<ee_sim::ids::UnitId> {
        crate::gamecpp::records::arena_unit_id(unit as u64)
    }
    /// Resolves an optional unit ID to its transitional handle (0 when absent).
    fn unit_handle_of(&self, id: Option<ee_sim::ids::UnitId>) -> usize {
        crate::gamecpp::records::unit_handle_opt(id)
    }
    /// A bucket is a bounded run in the owner's linked list, not a registry lookup.
    fn find_bucket_unit(&mut self, bucket: EeRtsUnitBucket, wanted: u32) -> usize {
        if bucket.count == 0 {
            return 0;
        }
        crate::gamecpp::records::with_units(|units| find_bucket_unit(units, bucket, wanted))
    }
    /// Reads the unit's owned tile-chain link (`Unit::tile_node`).
    fn unit_tile_link(&mut self, unit: usize) -> Option<RtsUnitLink> {
        crate::gamecpp::records::with_unit(unit, |u| u.tile_node)
    }
    /// Sets or clears the unit's owned tile-chain link (`Unit::tile_node`) and keeps `mTileNode` in sync.
    fn set_unit_tile_link(&mut self, unit: usize, link: Option<RtsUnitLink>) {
        crate::gamecpp::records::with_units_mut(|units| {
            let id = crate::gamecpp::records::unit_id_in(units, unit as u64).expect("live unit");
            let u = units.get_mut(id).expect("live unit");
            u.tile_node = link;
            u.rts.mTileNode = link.and_then(|_| ee_sim::ids::TileNodeHandle::from_u64(id.to_raw()));
        });
    }
    /// Mutates the unit's owned tile-chain link in place if present.
    fn with_unit_tile_link_mut(&mut self, unit: usize, f: impl FnOnce(&mut RtsUnitLink)) {
        crate::gamecpp::records::with_unit_mut(unit, |u| {
            if let Some(link) = &mut u.tile_node {
                f(link);
            }
        });
    }
}

#[cfg(not(test))]
impl UnitsCpp for ee_base::shim::ShimFfi {}

/// The player's records the bodies write in place: its `EeUnitsRtsPlayerFields` base and its `mFirstUnit` and
/// `mLastUnit` (`EeUnitsPlayerObjects`). The game reaches them through `EePlayerHead` (ee_sim player_objects.rs); the
/// tests' world answers its own.
pub trait PlayerRecords {
    fn with_player_fields<R>(&mut self, player: usize, f: impl FnOnce(&EeUnitsRtsPlayerFields) -> R) -> R;
    fn with_player_fields_mut<R>(&mut self, player: usize, f: impl FnOnce(&mut EeUnitsRtsPlayerFields) -> R) -> R;
    fn first_unit(&mut self, player: usize) -> usize;
    fn set_first_unit(&mut self, player: usize, unit: usize);
    fn last_unit(&mut self, player: usize) -> usize;
    fn set_last_unit(&mut self, player: usize, unit: usize);
    /// the player's pending or killed units (`EE_UNITS_LISTS_PENDING`, `_KILLED`: its Rust lists, `mLists`)
    fn with_unit_list<R>(&mut self, player: usize, list: u32, f: impl FnOnce(&mut Vec<u64>) -> R) -> R;
}

use ee_sim::units::player_lists::{EE_UNITS_LISTS_KILLED as KILLED, EE_UNITS_LISTS_PENDING as PENDING};

fn list_len<C: PlayerRecords>(c: &mut C, player: usize, list: u32) -> usize {
    c.with_unit_list(player, list, |l| l.len())
}

fn list_at<C: PlayerRecords>(c: &mut C, player: usize, list: u32, i: usize) -> usize {
    c.with_unit_list(player, list, |l| l[i] as usize)
}

fn list_clear<C: PlayerRecords>(c: &mut C, player: usize, list: u32) {
    c.with_unit_list(player, list, |l| l.clear())
}

#[cfg(not(test))]
fn rts_fields_mut<'a>(player: usize) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: the live player's record
    crate::gamecpp::records::pl_rts_mut(player)
}

#[cfg(not(test))]
fn player_objects_mut<'a>(player: usize) -> &'a mut ee_sim::units::player_objects::EeUnitsPlayerObjects {
    // SAFETY: the live player's objects record
    crate::gamecpp::pobj(player)
}

#[cfg(not(test))]
impl PlayerRecords for ee_base::shim::ShimFfi {
    fn with_player_fields<R>(&mut self, player: usize, f: impl FnOnce(&EeUnitsRtsPlayerFields) -> R) -> R {
        f(rts_fields_mut(player))
    }
    fn with_player_fields_mut<R>(&mut self, player: usize, f: impl FnOnce(&mut EeUnitsRtsPlayerFields) -> R) -> R {
        f(rts_fields_mut(player))
    }
    fn first_unit(&mut self, player: usize) -> usize {
        player_objects_mut(player).mFirstUnit.raw()
    }
    fn set_first_unit(&mut self, player: usize, unit: usize) {
        player_objects_mut(player).mFirstUnit = ee_sim::units::player_objects::UnitPtrHandle::from_raw(unit);
    }
    fn last_unit(&mut self, player: usize) -> usize {
        player_objects_mut(player).mLastUnit.raw()
    }
    fn set_last_unit(&mut self, player: usize, unit: usize) {
        player_objects_mut(player).mLastUnit = ee_sim::units::player_objects::UnitPtrHandle::from_raw(unit);
    }
    fn with_unit_list<R>(&mut self, player: usize, list: u32, f: impl FnOnce(&mut Vec<u64>) -> R) -> R {
        ee_sim::units::player_lists::with_player_lists_mut(player as u64, |lists| f(&mut lists.lists[list as usize]))
            .expect("live player for mLists")
    }
}

pub use ee_sim::units::player_objects::EeRtsUnitBucket;

/// The unit's record members the lists use (units round 15: `mTileNode`, `mNext`, `mPrevious`, `mTile` and `mPlayer`
/// are `EeUnitsRtsUnitFields` members).
fn tile_node<C: UnitsCpp>(c: &mut C, unit: usize) -> usize {
    ee_sim::ids::TileNodeHandle::opt_raw(c.with_unit_fields(unit, |f| f.mTileNode))
}
fn next_unit<C: UnitsCpp>(c: &mut C, unit: usize) -> usize {
    let id = c.with_unit_fields(unit, |f| f.mNext);
    c.unit_handle_of(id)
}
fn prev_unit<C: UnitsCpp>(c: &mut C, unit: usize) -> usize {
    let id = c.with_unit_fields(unit, |f| f.mPrevious);
    c.unit_handle_of(id)
}
fn set_prev_unit<C: UnitsCpp>(c: &mut C, unit: usize, prev: usize) {
    let id = c.unit_id_of(prev);
    c.with_unit_fields_mut(unit, |f| f.mPrevious = id);
}

/// The unit's link's two members (`RTSUnitLink`: next, then previous).
#[derive(Clone, Copy)]
enum LinkSlot {
    Next = 0,
    Prev = 1,
}
fn link_pair<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) -> Option<(usize, usize)> {
    c.unit_tile_link(unit).map(|l| (l.next, l.prev))
}
fn set_link<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize, which: LinkSlot, value: usize) {
    c.with_unit_tile_link_mut(unit, |l| match which {
        LinkSlot::Next => l.next = value,
        LinkSlot::Prev => l.prev = value,
    });
}
fn head_first_slot_mut<'a, C: UnitsCpp>(c: &mut C, head: usize) -> &'a mut usize {
    // SAFETY: the head's member
    crate::gamecpp::records::at_head_mut(c.head_first_slot(head) as usize, 0)
}
fn head_first<C: UnitsCpp>(c: &mut C, head: usize) -> usize {
    *head_first_slot_mut(c, head)
}
fn set_head_first<C: UnitsCpp>(c: &mut C, head: usize, unit: usize) {
    *head_first_slot_mut(c, head) = unit;
}
/// No tile (`-10000`).
const OFF_MAP: i32 = -10000;

macro_rules! failed {
    ($c:expr, $where:expr, $what:expr, $unit:expr, $other:expr) => {
        list_failed($c, $where, $what, $unit, $other)
    };
}

/// Whether the unit chains are checked (`EE_CHECK_UNIT_LIST` set, not "0"; read once, said once on stderr).
fn check_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(test)
        || *ON.get_or_init(|| {
            let on = std::env::var_os("EE_CHECK_UNIT_LIST").is_some_and(|v| !v.is_empty() && v != "0");
            if on {
                eprintln!("EE-UNITLIST: checking the unit chains (EE_CHECK_UNIT_LIST)");
            }
            on
        })
}

/// `RTSUnitListFailed`: the broken chain reported on stderr (where, what, the unit and its links, the other unit's or
/// the chain head's), then the process stops (a test panics with `what`).
fn list_failed<C: UnitsCpp + PlayerRecords>(c: &mut C, where_: &CStr, what: &CStr, unit: usize, other: usize) {
    let text = |p: &CStr| p.to_string_lossy().into_owned();
    let mut line = format!("EE-UNITLIST FAILED in {}: {}; ", text(where_), text(what));
    let links = |c: &mut C, u: usize| link_pair(c, u).map_or((0, 0), |(next, prev)| (prev, next));
    if unit != 0 {
        let (id, x, y, valid) = c.with_unit_fields(unit, |f| (f.mUnitID, f.mTileX, f.mTileY, f.mIsValid as i32));
        let node = tile_node(c, unit);
        let (prev, next) = links(c, unit);
        line += &format!(
            "unit {unit:#x} id {id:08x} x {x} y {y} valid {valid} node {node:#x} prev {prev:#x} next {next:#x}"
        );
    } else {
        line += "unit 0x0 id 00000000 x 0 y 0 valid -1 node 0x0 prev 0x0 next 0x0";
    }
    if other != 0 && c.dummy_head(other) == 0 {
        let (id, x, valid) = c.with_unit_fields(other, |f| (f.mUnitID, f.mTileX, f.mIsValid as i32));
        let (prev, next) = links(c, other);
        line += &format!("; other {other:#x} id {id:08x} x {x} valid {valid} prev {prev:#x} next {next:#x}");
    } else if other != 0 {
        line += &format!("; other: the chain's head {other:#x}");
    }
    eprintln!("{line}");
    #[cfg(test)]
    panic!("{}", text(what));
    #[cfg(not(test))]
    std::process::abort();
}

/// A unit (or a chain head) is in a chain: a head always is; a unit has a previous link.
fn in_chain<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) -> bool {
    if c.dummy_head(unit) != 0 {
        return true;
    }
    link_pair(c, unit).is_some_and(|(_, prev)| prev != 0)
}

/// `RTSCheckNeighbours` (debugging): the unit's neighbours point back at it.
fn check_neighbours<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize, where_: &core::ffi::CStr) {
    let (next, prev) = link_pair(c, unit).unwrap_or((0, 0));
    if prev == 0 {
        if next != 0 {
            failed!(c, where_, c"a next link without a previous one", unit, next);
        }
        return;
    }
    let head = c.dummy_head(prev);
    if head != 0 {
        if head_first(c, head) != unit {
            failed!(c, where_, c"the head's first unit is another", unit, prev);
        }
    } else if link_pair(c, prev).is_none_or(|(pnext, _)| pnext != unit) {
        failed!(c, where_, c"the previous unit's next is another", unit, prev);
    } else if !in_chain(c, prev) {
        failed!(c, where_, c"the previous unit is in no chain", unit, prev);
    }
    if next != 0 && link_pair(c, next).is_none_or(|(_, nprev)| nprev != unit) {
        failed!(c, where_, c"the next unit's previous is another", unit, next);
    }
}

/// `RTSCheckUnitList` (debugging, `EE_CHECK_UNIT_LIST`): a whole chain walked.
pub fn check_unit_list<C: UnitsCpp + PlayerRecords>(c: &mut C, head: usize, where_: &CStr) {
    if !check_on() || head == 0 {
        return;
    }
    let mut prev = head;
    let mut count: u32 = 0;
    let mut unit = head_first(c, head);
    while unit != 0 {
        let Some((unext, uprev)) = link_pair(c, unit) else {
            list_failed(c, where_, c"a unit in the chain has no node", unit, prev);
            return;
        };
        if uprev != prev {
            list_failed(c, where_, c"a unit's previous is not the unit before it", unit, prev);
        }
        if !c.with_unit_fields(unit, |f| f.mIsValid) {
            list_failed(c, where_, c"an invalid (removed) unit is in the chain", unit, prev);
        }
        count += 1;
        if count > (1 << 22) {
            list_failed(c, where_, c"the chain loops (over 4M units)", unit, prev);
        }
        prev = unit;
        unit = unext;
    }
}

/// `RTSUnit::Reset`: no id, no node, tile or neighbours, off the map, no owner, flags cleared.
pub fn reset<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) {
    c.with_unit_fields_mut(unit, |f| {
        f.mUnitID = 0xffff_ffff;
        f.mTileNode = None;
        f.mTile = None;
        f.mTileX = OFF_MAP;
        f.mTileY = OFF_MAP;
        f.mNext = None;
        f.mPrevious = None;
        f.mPlayer = None;
        f.mIsQueuedForDelete = false;
        f.mIsEditorSelected = false;
        f.mIsValid = false;
        f.mIsNodeFreed = false;
    });
    c.set_unit_tile_link(unit, None);
}

/// `RTSUnit::RTSUnit`'s body: reset, not valid, the node freed.
pub fn construct<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) {
    c.with_unit_fields_mut(unit, |f| {
        f.mObjectKind.mValue = 0;
        f.mInUnitStore = false;
    });
    reset(c, unit);
    c.with_unit_fields_mut(unit, |f| {
        f.mIsValid = false;
        f.mIsNodeFreed = true;
    });
}

/// `RTSUnit::Initialize`: reset, valid, a new link unless `linked` is 0.
pub fn initialize<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize, linked: i32) {
    reset(c, unit);
    c.set_unit_tile_link(unit, (linked != 0).then(RtsUnitLink::default));
    c.with_unit_fields_mut(unit, |f| {
        f.mIsValid = true;
        f.mIsNodeFreed = false;
    });
}

/// `RTSUnit::RemoveFromList`: out of its owner's list.
pub fn remove_from_list<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) {
    let (next_id, prev_id) = c.with_unit_fields(unit, |f| (f.mNext, f.mPrevious));
    let next = c.unit_handle_of(next_id);
    let prev = c.unit_handle_of(prev_id);
    if next != 0 {
        c.with_unit_fields_mut(next, |f| f.mPrevious = prev_id);
    }
    if prev != 0 {
        c.with_unit_fields_mut(prev, |f| f.mNext = next_id);
    }
    c.with_unit_fields_mut(unit, |f| {
        f.mNext = None;
        f.mPrevious = None;
    });
}

/// `RTSUnit::InsertAfter`: into its owner's list after `after` (null: alone).
pub fn insert_after<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize, after: usize) {
    remove_from_list(c, unit);
    if after != 0 {
        let unit_id = c.unit_id_of(unit);
        let after_next_id = c.with_unit_fields(after, |f| f.mNext);
        c.with_unit_fields_mut(unit, |f| f.mNext = after_next_id);
        c.with_unit_fields_mut(after, |f| f.mNext = unit_id);
        let next = c.unit_handle_of(after_next_id);
        if next != 0 {
            c.with_unit_fields_mut(next, |f| f.mPrevious = unit_id);
        }
    }
    set_prev_unit(c, unit, after);
}

/// `RTSUnit::Link`: into the tile chain after `after` (a unit, or the chain's head: then first).
pub fn link_after<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize, after: usize) {
    unlink(c, unit);
    let check = check_on();
    if check && !c.with_unit_fields(unit, |f| f.mIsValid) {
        failed!(c, c"RTSUnit::Link", c"linking a removed (invalid) unit", unit, after);
    }
    if check && !in_chain(c, after) {
        failed!(c, c"RTSUnit::Link", c"linking after a unit that is in no chain", unit, after);
    }
    let head = c.dummy_head(after);
    let next = if head != 0 {
        let first = head_first(c, head);
        set_link(c, unit, LinkSlot::Next, first);
        set_link(c, unit, LinkSlot::Prev, after);
        set_head_first(c, head, unit);
        first
    } else {
        let after_next = link_pair(c, after).map_or(0, |(n, _)| n);
        set_link(c, unit, LinkSlot::Next, after_next);
        set_link(c, unit, LinkSlot::Prev, after);
        set_link(c, after, LinkSlot::Next, unit);
        after_next
    };
    if next != 0 {
        set_link(c, next, LinkSlot::Prev, unit);
    }
    if check {
        check_neighbours(c, unit, c"RTSUnit::Link (after)");
    }
    c.store_linked(unit);
}

/// `RTSUnit::Unlink`: out of the tile chain.
pub fn unlink<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) {
    if check_on() {
        check_neighbours(c, unit, c"RTSUnit::Unlink (before)");
    }
    let (next, prev) = link_pair(c, unit).unwrap_or((0, 0));
    if next != 0 {
        set_link(c, next, LinkSlot::Prev, prev);
    }
    if prev != 0 {
        let head = c.dummy_head(prev);
        if head != 0 {
            set_head_first(c, head, next);
        } else {
            set_link(c, prev, LinkSlot::Next, next);
        }
    }
    set_link(c, unit, LinkSlot::Next, 0);
    set_link(c, unit, LinkSlot::Prev, 0);
    c.store_linked(unit);
}

/// `ESVERIFY_AT` of RTSUnit.cpp.
fn verify(ok: bool, line: u32, expression: &core::ffi::CStr) {
    if ok {
        return;
    }
    #[cfg(not(test))]
    ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Units\\RTSUnit.cpp", line, expression.to_bytes());
    #[cfg(test)]
    panic!("verify {line}: {expression:?}");
}

/// `RTSUnit::Invalidate`: out of the owner's list and the tile chain, not valid.
pub fn invalidate<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) {
    verify(c.with_unit_fields(unit, |f| f.mIsValid), 80, c"this->mIsValid == true");
    remove_from_list(c, unit);
    if tile_node(c, unit) != 0 {
        unlink(c, unit);
    }
    c.with_unit_fields_mut(unit, |f| f.mIsValid = false);
}

/// `RTSUnit::FreeNode`: out of the registry and the store, the link deleted.
pub fn free_node<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize) {
    verify(!c.with_unit_fields(unit, |f| f.mIsValid), 119, c"this->mIsValid == false");
    c.unregister(unit);
    c.store_remove(unit);
    c.set_unit_tile_link(unit, None);
    c.with_unit_fields_mut(unit, |f| f.mIsNodeFreed = true);
}

/// `RTSUnit::UpdateTile`: the map's tile at the unit's tile coordinates (off the map: none; no such tile: off the
/// map).
pub fn update_tile<C: UnitsCpp + PlayerRecords>(c: &mut C, unit: usize, map: usize) {
    let (tx, ty) = c.with_unit_fields(unit, |f| (f.mTileX, f.mTileY));
    if tx == OFF_MAP || ty == OFF_MAP {
        c.with_unit_fields_mut(unit, |f| f.mTile = None);
    } else {
        let tile = c.map_tile(map, tx, ty);
        c.with_unit_fields_mut(unit, |f| {
            if tile == 0 {
                f.mTileX = OFF_MAP;
                f.mTileY = OFF_MAP;
                f.mTile = None;
            } else {
                f.mTile = Some(ee_sim::ids::TilePos::new(tx as u16, ty as u16));
            }
        });
    }
}

// ---- the player

fn with_bucket_mut<C: UnitsCpp + PlayerRecords, R>(
    c: &mut C,
    player: usize,
    index: usize,
    f: impl FnOnce(&mut EeRtsUnitBucket) -> R,
) -> R {
    let slot = c.buckets(player).wrapping_add(index & 0x7f);
    f(crate::gamecpp::records::at_head_mut(slot as usize, 0))
}

/// `RTSPlayer::Reset`: no slot, no units, no ids, flags cleared.
pub fn player_reset<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize) {
    c.set_first_unit(player, 0);
    c.set_last_unit(player, 0);
    c.with_player_fields_mut(player, |f| {
        f.mSlot = 0xff;
        f.mNextUniqueID = 0;
        f.mPlayerID = 0;
        f.mUnitCount = 0;
        f.mSeesAll = false;
        f.mSaveVisMap = false;
        f.mObserverMode = false;
    });
}

/// `RTSPlayer::AddPendingUnits`: every pending unit added (a virtual), the list optionally released.
pub fn add_pending_units<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, keep_id: bool, release: bool) {
    let mut i = 0;
    while i < list_len(c, player, PENDING) {
        let u = list_at(c, player, PENDING, i);
        c.add_unit_virtual(player, u, keep_id);
        i += 1;
    }
    if release {
        c.release_pending_virtual(player);
    }
}

/// `RTSPlayer::ReleasePendingUnits`: every pending unit dereferenced, the list emptied.
pub fn release_pending_units<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize) {
    let mut i = 0;
    while i < list_len(c, player, PENDING) {
        let u = list_at(c, player, PENDING, i);
        c.unit_dereference(u);
        i += 1;
    }
    list_clear(c, player, PENDING);
}

/// `RTSPlayer::AddUnit`: a new id (the player's in the top byte, the next unique one below; its sight placed when
/// it is linked) unless `keep_id`, then `InsertUnit`.
pub fn add_unit<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, unit: usize, keep_id: bool) {
    if !keep_id {
        let new_id = c.with_player_fields_mut(player, |f| {
            let id = f.mPlayerID.wrapping_mul(0x100_0000).wrapping_add(f.mNextUniqueID);
            f.mNextUniqueID = (f.mNextUniqueID + 1) & 0xff_ffff;
            id
        });
        c.with_unit_fields_mut(unit, |uf| uf.mUnitID = new_id);
        if tile_node(c, unit) != 0 {
            c.sight_on(unit);
        }
    }
    insert_unit(c, player, unit);
}

/// `RTSPlayer::InsertUnit`: the unit referenced, registered, owned and stored, then into the player's list: in
/// its bucket's chain (after the bucket's first unit), or at the end for a new bucket.
pub fn insert_unit<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, unit: usize) {
    let id = c.with_unit_fields(unit, |f| f.mUnitID);
    c.unit_reference(unit);
    c.register(unit);
    let player_id = c.with_player_fields(player, |f| f.mPlayerID);
    let pid = ee_sim::ids::PlayerId::new(player_id as u8);
    c.with_unit_fields_mut(unit, |f| f.mPlayer = pid);
    c.store_insert(unit, player_id, player);
    c.with_player_fields_mut(player, |f| f.mUnitCount = f.mUnitCount.wrapping_add(1));
    let (b_first, b_count) = with_bucket_mut(c, player, id as usize, |b| (b.first, b.count));
    if c.first_unit(player) == 0 {
        insert_after(c, unit, 0);
        c.set_first_unit(player, unit);
        c.set_last_unit(player, unit);
        with_bucket_mut(c, player, id as usize, |b| {
            b.first = unit;
            b.count = 1;
        });
    } else if b_count == 0 {
        let last = c.last_unit(player);
        insert_after(c, unit, last);
        c.set_last_unit(player, unit);
        with_bucket_mut(c, player, id as usize, |b| {
            b.first = unit;
            b.count = 1;
        });
    } else {
        insert_after(c, unit, b_first);
        if c.with_unit_fields(unit, |f| f.mNext.is_none()) {
            c.set_last_unit(player, unit);
        }
        with_bucket_mut(c, player, id as usize, |b| b.count += 1);
    }
}

/// `RTSPlayer::RemoveKilledUnits`: every killed unit out of the player (its sight removed when linked and the
/// player keeps a visibility map; the list's ends and its bucket fixed; out of the store; invalidated and
/// dereferenced), the virtuals around each removal and after all of them.
pub fn remove_killed_units<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize) {
    let mut i = 0;
    while i < list_len(c, player, KILLED) {
        let unit = list_at(c, player, KILLED, i);
        let id = c.with_unit_fields(unit, |f| f.mUnitID);
        if tile_node(c, unit) != 0 && c.with_player_fields(player, |f| f.mSaveVisMap) {
            c.sight_off(unit);
        }
        c.removing_unit(player, unit);
        let next = next_unit(c, unit);
        if c.first_unit(player) == unit {
            c.set_first_unit(player, next);
        }
        if c.last_unit(player) == unit {
            let prev = prev_unit(c, unit);
            c.set_last_unit(player, prev);
        }
        with_bucket_mut(c, player, id as usize, |b| {
            b.count = b.count.wrapping_sub(1);
            if b.count != 0 && b.first == unit {
                b.first = next;
            } else if b.count == 0 {
                b.first = 0;
            }
        });
        remove_from_list(c, unit);
        c.store_remove(unit);
        c.unit_removed(player, unit);
        c.with_player_fields_mut(player, |f| f.mUnitCount = f.mUnitCount.wrapping_sub(1));
        c.unit_invalidate(unit);
        c.unit_dereference(unit);
        i += 1;
    }
    c.removals_done(player);
    list_clear(c, player, KILLED);
}

/// `RTSPlayer::GetChecksum`: the name's, then ("RTSPlayer-HashChecksum", 0) and ("RTSPlayer", id * 10 + units +
/// next id).
pub fn player_checksum<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, checksum: usize) {
    let value = c.with_player_fields(player, |f| {
        f.mPlayerID.wrapping_mul(10).wrapping_add(f.mUnitCount).wrapping_add(f.mNextUniqueID)
    });
    c.name_checksum(player, checksum);
    c.checksum_add(checksum, c"RTSPlayer-HashChecksum", 0);
    c.checksum_add(checksum, c"RTSPlayer", value);
}

/// `RTSPlayer::GetPendingUnit`: NULL past the end.
pub fn pending_unit<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, index: u32) -> usize {
    if (index as usize) < list_len(c, player, PENDING) {
        return list_at(c, player, PENDING, index as usize);
    }
    0
}

/// Resolve the head once, then follow generational links with no additional
/// world accesses. The following bucket can be linked directly to this one.
fn find_bucket_unit(units: &ee_sim::world::unit::Units, bucket: EeRtsUnitBucket, wanted: u32) -> usize {
    let mut current = units.get_by_handle(bucket.first as u64);
    for _ in 0..bucket.count {
        let Some(unit) = current else { break };
        if unit.rts.mUnitID == wanted {
            return unit.as_handle() as usize;
        }
        current = unit.rts.mNext.and_then(|id| units.get(id));
    }
    0
}

/// `RTSPlayer::GetUnit`: by id through its bucket's chain.
pub fn player_unit<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, id: u32) -> usize {
    let bucket = with_bucket_mut(c, player, id as usize, |b| *b);
    c.find_bucket_unit(bucket, id)
}

/// `RTSPlayer::KillUnit`: queued for deletion once (or again when forced).
pub fn kill_unit<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, unit: usize, force: bool) {
    let queued = c.with_unit_fields(unit, |uf| uf.mIsQueuedForDelete);
    if !queued || force {
        c.with_unit_fields_mut(unit, |uf| uf.mIsQueuedForDelete = true);
        c.with_unit_list(player, KILLED, |l| l.push(unit as u64));
    }
}

/// `RTSPlayer::RepairPointers`: every unit's.
pub fn repair_pointers<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, first: u32, second: u32) -> i32 {
    let mut unit = c.first_unit(player);
    while unit != 0 {
        c.unit_repair_pointers(unit, first, second);
        unit = next_unit(c, unit);
    }
    0
}

/// `RTSPlayer::SaveUnits`: each bucket's count, then its units: the first, then from the chain's last back to
/// the second (the original's order); the first error.
pub fn save_units<C: UnitsCpp + PlayerRecords>(c: &mut C, player: usize, major: u32, minor: u32, file: usize) -> i32 {
    let mut result: i32 = 0;
    for i in 0..0x80 {
        let (count, mut unit) = with_bucket_mut(c, player, i, |b| (b.count, b.first));
        result = c.write_ulong(file, count);
        if result != 0 {
            return result;
        }
        if unit != 0 {
            result = c.save_unit(player, unit, major, minor, file);
            for _ in 0..count.wrapping_sub(1) {
                unit = next_unit(c, unit);
            }
            let mut j: u32 = 0;
            while j < count.wrapping_sub(1) && result == 0 {
                result = c.save_unit(player, unit, major, minor, file);
                unit = prev_unit(c, unit);
                j += 1;
            }
            if result != 0 {
                return result;
            }
        }
    }
    result
}

#[cfg(not(test))]
pub(crate) mod ffi {
    use super::*;
    use core::ffi::c_void;
    use ee_base::shim::ShimFfi as Ffi;

    /// EEPlayer's members the player's bodies call (were EEPlayer.cpp's `ee_rtspcpp_*` shims over one-line members):
    /// `AddUnit`, `ReleasePendingUnits`, `RemovingUnit`, `UnitRemoved`, `RemovalsDone`.
    pub(crate) mod player_calls {
        use core::ffi::c_void;
        use ee_sim::units::player_rest::{
            game::ee_units_player_rest, EE_UNITS_PLAYER_REST_REMOVING_UNIT, EE_UNITS_PLAYER_REST_UNIT_REMOVED,
        };

        fn pv(player: usize) -> *mut c_void {
            player as *mut c_void
        }

        /// `ESChecksum`'s record (lle/LowLevelEngine.h: one pointer to it).
        fn checksum_mut<'a>(checksum: usize) -> &'a mut ee_base::error::checksum::EeErrorChecksum {
            // SAFETY: a live ESChecksum's one member
            crate::gamecpp::records::at_head_mut::<ee_base::error::checksum::EeErrorChecksum>(
                *crate::gamecpp::records::at_head_mut::<usize>(checksum as usize, 0),
                0,
            )
        }

        /// `player->mName.GetChecksum(*checksum)` (player/tech round 12: was EEPlayer.cpp's ee_rtspcpp_name_checksum).
        pub fn name_checksum(player: usize, checksum: usize) {
            let t = crate::gamecpp::records::world_read();
            if let Some(p) = ee_sim::world::PlayerView::of(&t, player as u64) {
                let w = &p.player().names.mName;
                let text = (!w.is_null()).then(|| w.bytes());
                let sum = w.checksum();
                checksum_mut(checksum).add_wide(text, sum);
            }
        }

        /// `checksum->AddChecksum(name, value)` (player/tech round 12: was EEPlayer.cpp's ee_rtspcpp_checksum_add).
        pub fn checksum_add(checksum: usize, name: &core::ffi::CStr, value: u32) {
            checksum_mut(checksum).add(name.to_bytes(), value);
        }

        /// `EEPlayerUnits(player, 0, unit, keep_id)`.
        pub fn add_unit(player: usize, unit: usize, keep_id: bool) {
            if let Some(refs) = ee_sim::units::player::refs_of(player as u64) {
                ee_sim::units::player_units::ee_units_player_units(&refs, 0, unit as *mut c_void, keep_id, false);
            }
        }

        /// `ee_rts_eeplayer_release_pending_units(player)`.
        pub fn release_pending(player: usize) {
            super::ee_rts_eeplayer_release_pending_units(pv(player));
        }

        pub fn removing_unit(player: usize, unit: usize) {
            // SAFETY: the live player and its unit
            ee_units_player_rest(pv(player), EE_UNITS_PLAYER_REST_REMOVING_UNIT, unit as u64, 0, 0);
        }

        pub fn unit_removed(player: usize, unit: usize) {
            // SAFETY: as above
            ee_units_player_rest(pv(player), EE_UNITS_PLAYER_REST_UNIT_REMOVED, unit as u64, 0, 0);
        }

        /// `ee_units_store_insert_object(unit, owner, player)`.
        pub fn store_insert(unit: usize, owner: u32, player: usize) {
            ee_sim::units::us_fill::game::ee_units_store_insert_object(unit as u64, owner as u32, player as u64)
        }

        /// `ee_units_groups_player(player, 3)`.
        pub fn removals_done(player: usize) {
            // SAFETY: the live player
            ee_sim::units::group_host::ee_units_groups_player(pv(player), 3)
        }
    }

    /// `RTSUnit::RTSUnit`'s body.
    pub fn ee_rts_unit_construct(unit: *mut c_void) {
        construct(&mut Ffi, unit as usize)
    }

    /// `RTSUnit::Initialize`.
    pub fn ee_rts_unit_initialize(unit: *mut c_void, linked: i32) {
        initialize(&mut Ffi, unit as usize, linked)
    }

    /// `RTSUnit::Reset`.
    pub fn ee_rts_unit_reset(unit: *mut c_void) {
        reset(&mut Ffi, unit as usize)
    }

    /// `RTSUnit::Link`.
    pub fn ee_rts_unit_link(unit: *mut c_void, after: *mut c_void) {
        link_after(&mut Ffi, unit as usize, after as usize)
    }

    /// `RTSUnit::Unlink`.
    pub fn ee_rts_unit_unlink(unit: *mut c_void) {
        unlink(&mut Ffi, unit as usize)
    }

    /// `RTSUnit::Invalidate`.
    pub fn ee_rts_unit_invalidate(unit: *mut c_void) {
        invalidate(&mut Ffi, unit as usize)
    }

    /// `RTSUnit::FreeNode`.
    pub fn ee_rts_unit_free_node(unit: *mut c_void) {
        free_node(&mut Ffi, unit as usize)
    }

    /// `RTSUnit::UpdateTile`.
    pub fn ee_rts_unit_update_tile(unit: *mut c_void, map: *mut c_void) {
        update_tile(&mut Ffi, unit as usize, map as usize)
    }

    /// `RTSCheckUnitList`.
    pub fn ee_rts_unit_check_list(head: *const c_void, where_: &CStr) {
        check_unit_list(&mut Ffi, head as usize, where_)
    }

    /// `RTSPlayer::Reset`.
    pub fn ee_rts_player_reset(player: *mut c_void) {
        player_reset(&mut Ffi, player as usize)
    }

    /// `EEPlayer::AddPendingUnits`: the pending groups appended to the running ones (the player's
    /// `mGroupLists`: ee_sim group_obj.rs), then `RTSPlayer`'s.
    ///
    /// Note: drops the `PLAYER_GROUPS` write lock before calling `add_pending_units`, because
    /// `add_pending_units` may re-enter `release_pending` on the same player.
    pub fn ee_rts_eeplayer_add_pending_units(player: *mut c_void, keep_id: bool, release: bool) {
        let _ = ee_sim::units::group_obj::with_player_groups_mut(player as u64, |groups| {
            ee_sim::units::group_obj::ee_units_player_groups_do(groups, 0);
        });
        add_pending_units(&mut Ffi, player as usize, keep_id, release)
    }

    /// `EEPlayer::ReleasePendingUnits`: the pending groups cleared, then `RTSPlayer`'s.
    pub fn ee_rts_eeplayer_release_pending_units(player: *mut c_void) {
        let _ = ee_sim::units::group_obj::with_player_groups_mut(player as u64, |groups| {
            ee_sim::units::group_obj::ee_units_player_groups_do(groups, 1);
        });
        release_pending_units(&mut Ffi, player as usize)
    }

    /// `RTSPlayer::AddUnit`.
    pub fn ee_rts_player_add_unit(player: *mut c_void, unit: *mut c_void, keep_id: bool) {
        add_unit(&mut Ffi, player as usize, unit as usize, keep_id)
    }

    /// `RTSPlayer::RemoveKilledUnits`.
    pub fn ee_rts_player_remove_killed_units(player: *mut c_void) {
        remove_killed_units(&mut Ffi, player as usize)
    }

    /// `RTSPlayer::GetChecksum`.
    pub fn ee_rts_player_checksum(player: *mut c_void, checksum: *mut c_void) {
        player_checksum(&mut Ffi, player as usize, checksum as usize)
    }

    /// `RTSPlayer::GetPendingUnit`.
    pub fn ee_rts_player_pending_unit(player: *mut c_void, index: u32) -> *mut c_void {
        pending_unit(&mut Ffi, player as usize, index) as *mut c_void
    }

    /// `RTSPlayer::GetUnit`.
    pub fn ee_rts_player_unit(player: *mut c_void, id: u32) -> *mut c_void {
        player_unit(&mut Ffi, player as usize, id) as *mut c_void
    }

    /// `RTSPlayer::KillUnit`.
    pub fn ee_rts_player_kill_unit(player: *mut c_void, unit: *mut c_void, force: bool) {
        kill_unit(&mut Ffi, player as usize, unit as usize, force)
    }

    /// `RTSPlayer::RepairPointers`.
    pub fn ee_rts_player_repair_pointers(player: *mut c_void, first: u32, second: u32) -> i32 {
        repair_pointers(&mut Ffi, player as usize, first, second)
    }

    /// `RTSPlayer::SaveUnits`.
    pub fn ee_rts_player_save_units(player: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
        save_units(&mut Ffi, player as usize, major, minor, file as usize)
    }
}

// ---- the unit registry's C++ entry points (RTSUnit.cpp; LLE round 11) ----

/// The id of a unit without one.
const NO_ID: u32 = 0xffff_ffff;

/// `RTSResolveUnitID`: the registered unit of an id (NULL for the no-id value or an unregistered id).
pub fn ee_rts_unit_resolve(id: u32) -> *mut core::ffi::c_void {
    if id == NO_ID {
        return core::ptr::null_mut();
    }
    ee_sim::units::ffi::ee_units_resolve(id)
}

/// `RTSResolveUnitID` for a holder whose reference kept the unit alive: a unit invalidated since (out of every list)
/// still resolves, the original's holders kept pointers (the active lists' reference changes).
pub(crate) fn ee_rts_unit_resolve_referenced(id: u32) -> *mut core::ffi::c_void {
    if id == NO_ID {
        return core::ptr::null_mut();
    }
    ee_sim::units::ffi::ee_units_resolve_referenced(id)
}

/// `RTSRegisterUnit` (`register`) and `RTSUnregisterUnit`: the unit `unit` (whose record is `fields`) under its id,
/// unless it has none; an unregister leaves an entry that is another unit's.
pub fn ee_rts_unit_registry(fields: &EeUnitsRtsUnitFields, unit: *mut core::ffi::c_void, register: bool) {
    let id = fields.mUnitID;
    if id == NO_ID {
        return;
    }
    if register {
        ee_sim::units::ffi::ee_units_register(id, unit);
    } else {
        ee_sim::units::ffi::ee_units_unregister(id, unit);
    }
}

/// Report a missing ID once. A unit without an ID cannot be resolved.
pub fn unit_handle_id(fields: &EeUnitsRtsUnitFields) -> u32 {
    static REPORTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    let id = fields.mUnitID;
    if id == NO_ID && !REPORTED.swap(true, core::sync::atomic::Ordering::Relaxed) {
        eprintln!("EE-HANDLE: a handle to a unit without an id ({fields:p}): it resolves to nothing");
    }
    id
}

// (`RTSUnit::Describe`, `DescribeLong`: ee_sim units eu_describe.rs rts_text, units round 22)

#[cfg(test)]
mod tests {
    #[test]
    fn handles_preserve_the_full_id_and_unassigned_sentinel() {
        for id in [0, 0x8000_0000, NO_ID] {
            let fields = EeUnitsRtsUnitFields { mUnitID: id, ..Default::default() };
            assert_eq!(unit_handle_id(&fields), id);
        }
    }

    #[test]
    fn the_no_id_value_resolves_to_nothing() {
        assert!(ee_rts_unit_resolve(NO_ID).is_null());
    }

    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A small world: units with records and links, a player with buckets, and a log of the virtual calls.
    #[derive(Default)]
    struct World {
        fields: BTreeMap<usize, Box<EeUnitsRtsUnitFields>>,
        links: BTreeMap<usize, Option<RtsUnitLink>>,
        player: Box<EeUnitsRtsPlayerFields>,
        buckets: Vec<EeRtsUnitBucket>,
        first: Box<usize>,
        last: Box<usize>,
        pending: Vec<u64>,
        killed: Vec<u64>,
        heads: BTreeMap<usize, Box<usize>>,
        log: RefCell<Vec<String>>,
    }

    impl World {
        fn new() -> World {
            World {
                buckets: vec![EeRtsUnitBucket { first: 0, count: 0 }; 128],
                player: Box::new(EeUnitsRtsPlayerFields::default()),
                ..Default::default()
            }
        }
        fn unit(&mut self, u: usize) {
            let f = EeUnitsRtsUnitFields { mIsValid: true, ..Default::default() };
            self.fields.insert(u, Box::new(f));
        }
        fn note(&self, s: String) {
            self.log.borrow_mut().push(s);
        }
        fn order(&self) -> Vec<usize> {
            let mut v = Vec::new();
            let mut u = *self.first;
            while u != 0 {
                v.push(u);
                u = self.unit_handle_of(self.fields[&u].mNext);
            }
            v
        }
    }

    impl PlayerRecords for World {
        fn with_player_fields<R>(&mut self, _p: usize, f: impl FnOnce(&EeUnitsRtsPlayerFields) -> R) -> R {
            f(&self.player)
        }
        fn with_player_fields_mut<R>(&mut self, _p: usize, f: impl FnOnce(&mut EeUnitsRtsPlayerFields) -> R) -> R {
            f(&mut self.player)
        }
        fn first_unit(&mut self, _p: usize) -> usize {
            *self.first
        }
        fn set_first_unit(&mut self, _p: usize, unit: usize) {
            *self.first = unit;
        }
        fn last_unit(&mut self, _p: usize) -> usize {
            *self.last
        }
        fn set_last_unit(&mut self, _p: usize, unit: usize) {
            *self.last = unit;
        }
        fn with_unit_list<R>(&mut self, _p: usize, list: u32, f: impl FnOnce(&mut Vec<u64>) -> R) -> R {
            if list == PENDING {
                f(&mut self.pending)
            } else {
                f(&mut self.killed)
            }
        }
    }

    impl UnitsCpp for World {
        fn with_unit_fields<R>(&mut self, unit: usize, f: impl FnOnce(&EeUnitsRtsUnitFields) -> R) -> R {
            f(&self.fields[&unit])
        }
        fn with_unit_fields_mut<R>(&mut self, unit: usize, f: impl FnOnce(&mut EeUnitsRtsUnitFields) -> R) -> R {
            f(self.fields.get_mut(&unit).unwrap())
        }
        fn find_bucket_unit(&mut self, bucket: EeRtsUnitBucket, wanted: u32) -> usize {
            let mut unit = bucket.first;
            for _ in 0..bucket.count {
                if self.fields[&unit].mUnitID == wanted {
                    return unit;
                }
                unit = next_unit(self, unit);
            }
            0
        }
        fn unit_id_of(&self, unit: usize) -> Option<ee_sim::ids::UnitId> {
            (unit != 0).then(|| ee_sim::ids::UnitId::from_parts(unit as u32, 1))
        }
        fn unit_handle_of(&self, id: Option<ee_sim::ids::UnitId>) -> usize {
            id.map_or(0, |id| id.index() as usize)
        }
        fn unit_tile_link(&mut self, unit: usize) -> Option<RtsUnitLink> {
            self.links.get(&unit).copied().flatten()
        }
        fn set_unit_tile_link(&mut self, unit: usize, link: Option<RtsUnitLink>) {
            self.links.insert(unit, link);
            let id_raw = self.unit_id_of(unit).map_or(0, |id| id.to_raw());
            self.fields.get_mut(&unit).unwrap().mTileNode =
                link.and_then(|_| ee_sim::ids::TileNodeHandle::from_u64(id_raw));
        }
        fn with_unit_tile_link_mut(&mut self, unit: usize, f: impl FnOnce(&mut RtsUnitLink)) {
            if let Some(Some(link)) = self.links.get_mut(&unit) {
                f(link);
            }
        }
    }

    impl UnitsCppShims for World {
        fn dummy_head(&mut self, link: usize) -> usize {
            if self.heads.contains_key(&link) {
                link
            } else {
                0
            }
        }
        fn head_first_slot(&mut self, head: usize) -> *mut usize {
            &mut **self.heads.get_mut(&head).unwrap()
        }
        fn store_linked(&mut self, unit: usize) {
            self.note(format!("store_linked({unit})"));
        }
        fn store_remove(&mut self, unit: usize) {
            self.note(format!("store_remove({unit})"));
        }
        fn unregister(&mut self, unit: usize) {
            self.note(format!("unregister({unit})"));
        }
        fn map_tile(&mut self, _map: usize, x: i32, _y: i32) -> usize {
            if x < 0 {
                0
            } else {
                0x77
            }
        }
        fn sight_on(&mut self, unit: usize) {
            self.note(format!("sight_on({unit})"));
        }
        fn sight_off(&mut self, unit: usize) {
            self.note(format!("sight_off({unit})"));
        }
        fn unit_reference(&mut self, unit: usize) {
            self.note(format!("reference({unit})"));
        }
        fn unit_dereference(&mut self, unit: usize) {
            self.note(format!("dereference({unit})"));
        }
        fn unit_invalidate(&mut self, unit: usize) {
            self.note(format!("invalidate({unit})"));
            self.fields.get_mut(&unit).unwrap().mIsValid = false;
        }
        fn unit_repair_pointers(&mut self, unit: usize, _f: u32, _s: u32) {
            self.note(format!("repair({unit})"));
        }
        fn register(&mut self, unit: usize) {
            self.note(format!("register({unit})"));
        }
        fn store_insert(&mut self, unit: usize, id: u32, _p: usize) {
            self.note(format!("store_insert({unit}, {id})"));
        }
        fn buckets(&mut self, _p: usize) -> *mut EeRtsUnitBucket {
            self.buckets.as_mut_ptr()
        }
        fn add_unit_virtual(&mut self, p: usize, unit: usize, keep: bool) {
            add_unit(self, p, unit, keep);
        }
        fn release_pending_virtual(&mut self, p: usize) {
            release_pending_units(self, p);
        }
        fn removing_unit(&mut self, _p: usize, unit: usize) {
            self.note(format!("removing({unit})"));
        }
        fn unit_removed(&mut self, _p: usize, unit: usize) {
            self.note(format!("removed({unit})"));
        }
        fn removals_done(&mut self, _p: usize) {
            self.note("removals_done".into());
        }
        fn save_unit(&mut self, _p: usize, unit: usize, _a: u32, _b: u32, _f: usize) -> i32 {
            self.note(format!("save({unit})"));
            0
        }
        fn name_checksum(&mut self, _p: usize, _c: usize) {
            self.note("name_checksum".into());
        }
        fn checksum_add(&mut self, _c: usize, name: &CStr, value: u32) {
            self.note(format!("{}={value}", name.to_string_lossy()));
        }
        fn write_ulong(&mut self, _f: usize, value: u32) -> i32 {
            if value != 0 {
                self.note(format!("count({value})"));
            }
            0
        }
    }

    #[test]
    fn arena_bucket_stops_at_count_and_stale_next_id() {
        use ee_sim::world::unit::{Unit, Units};
        let mut units = Units::new();
        let (first_id, first) = units.insert(Box::new(Unit::new(true)), false);
        let (second_id, second) = units.insert(Box::new(Unit::new(true)), false);
        let head = units.get_mut(first_id).unwrap();
        head.rts.mNext = Some(second_id);
        head.rts.mUnitID = 7;
        units.get_mut(second_id).unwrap().rts.mUnitID = 135;
        assert_eq!(find_bucket_unit(&units, EeRtsUnitBucket { first: first as usize, count: 1 }, 135), 0);
        assert_eq!(find_bucket_unit(&units, EeRtsUnitBucket { first: first as usize, count: 2 }, 135), second as usize);
        units.remove(second_id).unwrap();
        let (replacement, _) = units.insert(Box::new(Unit::new(true)), false);
        units.get_mut(replacement).unwrap().rts.mUnitID = 135;
        assert_eq!(find_bucket_unit(&units, EeRtsUnitBucket { first: first as usize, count: 2 }, 135), 0);
    }

    #[test]
    fn ids_buckets_and_the_owner_list() {
        let mut w = World::new();
        w.player.mPlayerID = 2;
        // units 0x10.. get ids 2<<24 | 0, 1, ...: buckets 0, 1, then 0x80 wraps to bucket 0
        for u in [0x10, 0x11, 0x12] {
            w.unit(u);
        }
        w.player.mNextUniqueID = 0x7f;
        add_unit(&mut w, 1, 0x10, false); // id ..7f -> bucket 0x7f
        add_unit(&mut w, 1, 0x11, false); // id ..80 -> bucket 0
        w.fields.get_mut(&0x12).unwrap().mUnitID = 0x0200_00ff; // bucket 0x7f, kept
        add_unit(&mut w, 1, 0x12, true);
        assert_eq!(w.fields[&0x10].mUnitID, 0x0200_007f);
        assert_eq!(w.fields[&0x11].mUnitID, 0x0200_0080);
        assert_eq!(w.player.mNextUniqueID, 0x81);
        assert_eq!(w.player.mUnitCount, 3);
        // 0x12 joins bucket 0x7f's chain after its first unit
        assert_eq!(w.order(), [0x10, 0x12, 0x11]);
        assert_eq!(*w.last, 0x11);
        assert_eq!((w.buckets[0x7f].first, w.buckets[0x7f].count), (0x10, 2));
        assert_eq!(player_unit(&mut w, 1, 0x0200_00ff), 0x12);
        assert_eq!(player_unit(&mut w, 1, 0x0200_0080), 0x11);
        assert_eq!(player_unit(&mut w, 1, 0x0200_0001), 0);
        // save: bucket 0 (one unit), bucket 0x7f: the first, then the chain's last back to the second
        w.log.borrow_mut().clear();
        assert_eq!(save_units(&mut w, 1, 0, 0, 9), 0);
        assert_eq!(w.log.borrow().join(" "), "count(1) save(17) count(2) save(16) save(18)");
        // kill the middle one
        kill_unit(&mut w, 1, 0x12, false);
        kill_unit(&mut w, 1, 0x12, false);
        assert_eq!(w.killed, [0x12]);
        w.player.mSaveVisMap = true;
        w.log.borrow_mut().clear();
        remove_killed_units(&mut w, 1);
        assert_eq!(w.order(), [0x10, 0x11]);
        assert_eq!(w.buckets[0x7f].count, 1);
        assert_eq!(w.player.mUnitCount, 2);
        assert_eq!(
            w.log.borrow().join(" "),
            "removing(18) store_remove(18) removed(18) invalidate(18) dereference(18) removals_done"
        );
        // checksum: 2 * 10 + 2 + 0x81
        w.log.borrow_mut().clear();
        player_checksum(&mut w, 1, 5);
        assert_eq!(w.log.borrow().join(" "), "name_checksum RTSPlayer-HashChecksum=0 RTSPlayer=151");
    }

    #[test]
    fn the_tile_chain_links_after_a_head_or_a_unit() {
        let mut w = World::new();
        w.heads.insert(0x900, Box::new(0));
        for u in [0x10, 0x11, 0x12] {
            w.unit(u);
            initialize(&mut w, u, 1);
            w.fields.get_mut(&u).unwrap().mIsValid = true;
        }
        link_after(&mut w, 0x10, 0x900);
        link_after(&mut w, 0x11, 0x900); // first again: 0x11, 0x10
        link_after(&mut w, 0x12, 0x11); // 0x11, 0x12, 0x10
        let chain = |w: &mut World| {
            let mut v = Vec::new();
            let mut u = *w.heads[&0x900];
            while u != 0 {
                v.push(u);
                u = link_pair(w, u).map_or(0, |(n, _)| n);
            }
            v
        };
        assert_eq!(chain(&mut w), [0x11, 0x12, 0x10]);
        check_unit_list(&mut w, 0x900, c"test");
        unlink(&mut w, 0x11);
        assert_eq!(chain(&mut w), [0x12, 0x10]);
        assert_eq!(link_pair(&mut w, 0x12).unwrap().1, 0x900);
        invalidate(&mut w, 0x10);
        assert_eq!(chain(&mut w), [0x12]);
        assert!(!w.fields[&0x10].mIsValid);
        free_node(&mut w, 0x10);
        assert!(w.fields[&0x10].mIsNodeFreed);
        assert_eq!(w.fields[&0x10].mTileNode, None);
        // the tile
        w.fields.get_mut(&0x12).unwrap().mTileX = 4;
        w.fields.get_mut(&0x12).unwrap().mTileY = 5;
        update_tile(&mut w, 0x12, 1);
        assert_eq!(w.fields[&0x12].mTile, Some(ee_sim::ids::TilePos::new(4, 5)));
        w.fields.get_mut(&0x12).unwrap().mTileX = -3;
        update_tile(&mut w, 0x12, 1);
        assert_eq!((w.fields[&0x12].mTile, w.fields[&0x12].mTileX), (None, OFF_MAP));
    }
}
