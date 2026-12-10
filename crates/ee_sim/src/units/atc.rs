//! `EEAirTrafficControl` whole (0x54e839..0x551c28; RUST_PLAN R5b.4, the thirtieth round): one per player and air
//! traffic type, the airports its planes are routed to, each with a landing and a takeoff queue, and the player's air
//! cargo totals. The state is Rust's ([`EeUnitsAtc`], owned by the C++ object's `mRust`); the units (the airports and
//! the queued planes, each holding one reference while listed) are the C++ objects' addresses, read and changed by
//! host operations ([`EeUnitsAtcFn`]). Its Load and Save are atc_save.rs's.
//!
//! The bodies are the C++ ones in their order. The host may call back into the same object while one of them runs
//! (a plane's `Kill` takes its weight off the used cargo; a rerouted plane's `ActionChanged` queues it at its new
//! airport), so no Rust reference to the state lives across a host call: every access borrows it anew through the
//! raw pointer, and the queues are walked by index with their lengths read each step.
//!
//! Kept quirks: `QueueRequest` refuses every non-zero kind while the used cargo is over the maximum; an airport's
//! room counts a landing plane not yet inside and a departing one still inside; `ClearAirportQueue` matches the
//! families of kinds 1-3 and only idle planes; `UpdateLandings` stops at the first plane that landed or died and
//! never lets a landing block the takeoffs (the original's always-false test); a lost airport's departing planes
//! low outside it die, its landing ones go to the nearest airport with room or die. The candidates' sort is stable
//! (the original's `std::sort` sorted its few candidates by insertion, which keeps equal distances in order).

#![allow(clippy::unnecessary_cast)]

use crate::ids::AtcId;
use crate::units::player_objects::UnitPtrHandle;
use ee_base::math::types::GeTransformation;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt::Write as _;

/// Allocates a new `EeUnitsAtc` in [`World`](crate::world::World)'s ATC arena and returns its id.
pub(crate) fn alloc_atc(state: EeUnitsAtc) -> AtcId {
    crate::world::game_hooks::with_world_mut(|w| w.atcs_mut().insert(state))
}

/// Borrows the live `EeUnitsAtc` `id` (None when it is gone).
pub fn with_atc<R>(id: AtcId, f: impl FnOnce(&EeUnitsAtc) -> R) -> Option<R> {
    crate::world::game_hooks::with_world(|w| w.atcs().get(id).map(f))
}

/// Mutably borrows the live `EeUnitsAtc` `id` (None when it is gone).
pub fn with_atc_mut<R>(id: AtcId, f: impl FnOnce(&mut EeUnitsAtc) -> R) -> Option<R> {
    crate::world::game_hooks::with_world_mut(|w| w.atcs_mut().get_mut(id).map(f))
}

/// A unit: the C++ object's address (an `EEComplexUnit*`), or between a load and `RepairPointers` its saved id.
pub type Unit = *mut c_void;

/// One queued plane: the unit and the kind of request (1 a landing, any other a takeoff).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub unit: UnitPtrHandle,
    pub kind: u32,
}

impl Item {
    pub fn new(unit: Unit, kind: u32) -> Self {
        Self { unit: UnitPtrHandle::from_ptr(unit.cast()), kind }
    }
    pub fn unit_ptr(self) -> Unit {
        self.unit.as_ptr().cast()
    }
}

/// One airport with its queues.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub landing: VecDeque<Item>,
    pub takeoff: VecDeque<Item>,
    pub airport: UnitPtrHandle,
}

impl Slot {
    pub fn new(airport: Unit) -> Slot {
        Slot { landing: VecDeque::new(), takeoff: VecDeque::new(), airport: UnitPtrHandle::from_ptr(airport.cast()) }
    }
    pub fn airport_ptr(&self) -> Unit {
        self.airport.as_ptr().cast()
    }
}

/// The class's state (`mSlots`, `mMaxCargo`, `mUsedCargo`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsAtc {
    pub slots: Vec<Slot>,
    pub max_cargo: i32,
    pub used_cargo: i32,
}

/// A candidate airport for a reroute (`EEATCCandidate`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub airport: Unit,
    pub distance: f32,
    pub free: i32,
}

/// One host operation's values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsAtcIo {
    pub a: i64,
    pub b: i64,
    pub f: f32,
    /// a location's x, y, z
    pub p: [f32; 3],
}

/// The host: `(ctx, op, [unit, other], io) -> the answer`.
pub type EeUnitsAtcFn = fn(usize, i32, [u64; 2], &mut EeUnitsAtcIo) -> i64;

// ---- the host operations (the callback's `op`)
/// the unit's class's `mWeight`
pub const EE_UNITS_ATC_WEIGHT: i32 = 1;
/// the unit's class's `mTransportCapacity`
pub const EE_UNITS_ATC_TRANSPORT_CAPACITY: i32 = 2;
/// `unit->Reference()`
pub const EE_UNITS_ATC_REFERENCE: i32 = 3;
/// `unit->Dereference()`
pub const EE_UNITS_ATC_DEREFERENCE: i32 = 4;
/// `mIsClearanceGranted`, written only when it differs: = `io.a != 0`
pub const EE_UNITS_ATC_SET_CLEARANCE: i32 = 5;
/// `mIsClearanceGranted`
pub const EE_UNITS_ATC_CLEARANCE: i32 = 6;
/// `mHitPoints`
pub const EE_UNITS_ATC_HIT_POINTS: i32 = 7;
/// the airport's `mCargoRoom`
pub const EE_UNITS_ATC_CARGO_ROOM: i32 = 8;
/// whether `other` is in the airport `unit`'s `mCargo`
pub const EE_UNITS_ATC_IN_CARGO: i32 = 9;
/// the unit's class's `mFamily`
pub const EE_UNITS_ATC_FAMILY: i32 = 10;
/// `GetCommandType()`
pub const EE_UNITS_ATC_COMMAND_TYPE: i32 = 11;
/// the airport `unit`'s exiting unit set to -1 when it is set and its passenger is the plane `other`
pub const EE_UNITS_ATC_RELEASE_EXITING: i32 = 12;
/// `mTileX` into `io.a`, `mTileY` into `io.b`
pub const EE_UNITS_ATC_TILE: i32 = 13;
/// the physical model's location: x, y, z into `io.p`
pub const EE_UNITS_ATC_LOCATION: i32 = 14;
/// the unit's class's `mAirTrafficType`
pub const EE_UNITS_ATC_AIR_TRAFFIC_TYPE: i32 = 15;
/// the unit's class's `GetCruiseAltitude()` into `io.f`
pub const EE_UNITS_ATC_CRUISE_ALTITUDE: i32 = 16;
/// `mContainer != NULL`
pub const EE_UNITS_ATC_IN_CONTAINER: i32 = 17;
/// `Kill(1, 0, 0)`
pub const EE_UNITS_ATC_KILL: i32 = 18;
/// `SetHomeBase(other)`, `StartAction(kActionRequestLanding)`, the class's `ActionChanged(unit)`
pub const EE_UNITS_ATC_REROUTE: i32 = 19;
/// the unit's class is an airplane or a planet spaceship (by category)
pub const EE_UNITS_ATC_IS_AIRCRAFT: i32 = 20;
/// `mHomeBase`
pub const EE_UNITS_ATC_HOME_BASE: i32 = 21;
/// `GetUnitID()`
pub const EE_UNITS_ATC_UNIT_ID: i32 = 22;
/// the complex unit of id `io.a` in the world (`EEUnitCast<EEComplexUnit>(gWorld.GetUnit(id))`), or null
pub const EE_UNITS_ATC_RESOLVE: i32 = 23;
/// the dump's line: the NUL-terminated text at `unit`
pub const EE_UNITS_ATC_DUMP_LINE: i32 = 24;
/// the game's steps of the two composite calls (the FFI host makes them; the C++ answers each with one call):
/// `FindPassenger(io.a)` of the airport `unit`
pub const EE_UNITS_ATC_FIND_PASSENGER: i32 = 25;
/// `SetExitingUnitID(-1)`
pub const EE_UNITS_ATC_CLEAR_EXITING: i32 = 26;
/// `SetHomeBase(other)`
pub const EE_UNITS_ATC_SET_HOME_BASE: i32 = 27;
/// `StartAction(kActionRequestLanding)`
pub const EE_UNITS_ATC_REQUEST_LANDING: i32 = 28;
/// the class's `ActionChanged(unit)`
pub const EE_UNITS_ATC_ACTION_CHANGED: i32 = 29;

// the families and the command `ClearAirportQueue` tests (ee/EEUnitKind.h, ee/EEUnit.h)
const FAMILY_AIRCRAFT: i64 = 5;
const FAMILY_SPACE_FIGHTER: i64 = 0x39;
const FAMILY_BOMBER: i64 = 0x14;
const FAMILY_ATOMIC_BOMBER: i64 = 0x2a;
const ACTION_IDLE: i64 = 5000;

/// The host's side: the units' reads and the world calls.
pub trait AtcHost {
    fn call(&mut self, op: i32, unit: Unit, other: Unit, io: &mut EeUnitsAtcIo) -> i64;

    fn get(&mut self, op: i32, unit: Unit) -> i64 {
        self.call(op, unit, std::ptr::null_mut(), &mut EeUnitsAtcIo::default())
    }
    fn get2(&mut self, op: i32, unit: Unit, other: Unit) -> i64 {
        self.call(op, unit, other, &mut EeUnitsAtcIo::default())
    }
    fn weight(&mut self, unit: Unit) -> i32 {
        self.get(EE_UNITS_ATC_WEIGHT, unit) as i32
    }
    fn reference(&mut self, unit: Unit) {
        self.get(EE_UNITS_ATC_REFERENCE, unit);
    }
    fn dereference(&mut self, unit: Unit) {
        self.get(EE_UNITS_ATC_DEREFERENCE, unit);
    }
    fn set_clearance(&mut self, unit: Unit, value: bool) {
        self.call(
            EE_UNITS_ATC_SET_CLEARANCE,
            unit,
            std::ptr::null_mut(),
            &mut EeUnitsAtcIo { a: value as i64, ..Default::default() },
        );
    }
    fn hit_points(&mut self, unit: Unit) -> i32 {
        self.get(EE_UNITS_ATC_HIT_POINTS, unit) as i32
    }
    fn location(&mut self, unit: Unit) -> GeTransformation {
        let mut io = EeUnitsAtcIo::default();
        self.call(EE_UNITS_ATC_LOCATION, unit, std::ptr::null_mut(), &mut io);
        let mut t = GeTransformation::default();
        t.m[0][3] = io.p[0];
        t.m[1][3] = io.p[1];
        t.m[2][3] = io.p[2];
        t
    }
    fn cruise_altitude(&mut self, unit: Unit) -> f32 {
        let mut io = EeUnitsAtcIo::default();
        self.call(EE_UNITS_ATC_CRUISE_ALTITUDE, unit, std::ptr::null_mut(), &mut io);
        io.f
    }
    fn in_container(&mut self, unit: Unit) -> bool {
        self.get(EE_UNITS_ATC_IN_CONTAINER, unit) != 0
    }
    fn kill(&mut self, unit: Unit) {
        self.get(EE_UNITS_ATC_KILL, unit);
    }
    fn unit_id(&mut self, unit: Unit) -> u32 {
        self.get(EE_UNITS_ATC_UNIT_ID, unit) as u32
    }
}

/// The state behind its generational [`AtcId`] handle: each access a fresh borrow that ends before the next host call.
#[derive(Clone, Copy)]
pub struct AtcRef(AtcId);

impl AtcRef {
    /// The control `id`.
    pub fn new(id: AtcId) -> Self {
        Self(id)
    }
    /// The control's id.
    pub fn id(self) -> AtcId {
        self.0
    }
    pub(crate) fn with<R>(self, f: impl FnOnce(&mut EeUnitsAtc) -> R) -> R {
        with_atc_mut(self.0, f).expect("live AtcId")
    }
    fn slot_count(self) -> usize {
        self.with(|a| a.slots.len())
    }
    fn airport(self, s: usize) -> Unit {
        self.with(|a| a.slots[s].airport_ptr())
    }
    fn find(self, airport: Unit) -> Option<usize> {
        let h = UnitPtrHandle::from_ptr(airport.cast());
        self.with(|a| a.slots.iter().position(|s| s.airport == h))
    }
    /// The queue `takeoff` of slot `s`, its item `i` (none past the end).
    fn item(self, s: usize, takeoff: bool, i: usize) -> Option<Item> {
        self.with(|a| {
            let slot = a.slots.get(s)?;
            let q = if takeoff { &slot.takeoff } else { &slot.landing };
            q.get(i).copied()
        })
    }
    fn remove_item(self, s: usize, takeoff: bool, i: usize) {
        self.with(|a| {
            if let Some(slot) = a.slots.get_mut(s) {
                let q = if takeoff { &mut slot.takeoff } else { &mut slot.landing };
                if i < q.len() {
                    q.remove(i);
                }
            }
        })
    }
    fn set_item_unit(self, s: usize, takeoff: bool, i: usize, unit: Unit) {
        self.with(|a| {
            let slot = &mut a.slots[s];
            let q = if takeoff { &mut slot.takeoff } else { &mut slot.landing };
            q[i].unit = UnitPtrHandle::from_ptr(unit.cast());
        })
    }
}

// ---- the bodies

/// The destructor (0x54e8d3): every queued plane and every airport dereferenced, the airports dropped.
pub fn destroy<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) {
    let mut s = 0;
    while s < p.slot_count() {
        for takeoff in [true, false] {
            let mut i = 0;
            while let Some(item) = p.item(s, takeoff, i) {
                h.dereference(item.unit_ptr());
                i += 1;
            }
        }
        p.with(|a| {
            a.slots[s].landing.clear();
            a.slots[s].takeoff.clear();
        });
        let airport = p.airport(s);
        h.dereference(airport);
        s += 1;
    }
    p.with(|a| a.slots.clear());
}

/// `AddCargoWeight` (0x54e9a8).
pub fn add_cargo_weight<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) {
    let w = h.weight(unit);
    p.with(|a| a.used_cargo = a.used_cargo.wrapping_add(w));
}

/// `RemoveCargoWeight` (0x54fc39).
pub fn remove_cargo_weight<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) {
    let w = h.weight(unit);
    p.with(|a| a.used_cargo = a.used_cargo.wrapping_sub(w));
}

/// `AddAirport` (0x54e9bb): a slot with empty queues, the airport referenced, its capacity added.
pub fn add_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) {
    h.reference(airport);
    p.with(|a| a.slots.push(Slot::new(airport)));
    let capacity = h.get(EE_UNITS_ATC_TRANSPORT_CAPACITY, airport) as i32;
    p.with(|a| a.max_cargo = a.max_cargo.wrapping_add(capacity));
}

/// `GetRoom` (0x54eb2c): the airport's free room, a landing plane not yet inside and a departing one still inside
/// counted.
pub fn room<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) -> i32 {
    let airport = p.airport(s);
    let mut free = h.get(EE_UNITS_ATC_CARGO_ROOM, airport) as i32;
    let mut i = 0;
    while let Some(item) = p.item(s, false, i) {
        if h.get2(EE_UNITS_ATC_IN_CARGO, airport, item.unit_ptr()) == 0 {
            free = free.wrapping_sub(h.weight(item.unit_ptr()));
        }
        i += 1;
    }
    let mut i = 0;
    while let Some(item) = p.item(s, true, i) {
        if h.get2(EE_UNITS_ATC_IN_CARGO, airport, item.unit_ptr()) != 0 {
            free = free.wrapping_add(h.weight(item.unit_ptr()));
        }
        i += 1;
    }
    free
}

/// `RemoveFromEntry` (0x54eed0): the plane (every plane when null) out of slot `s`'s queues, its clearance revoked.
pub fn remove_from_entry<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize, unit: Unit) {
    for takeoff in [false, true] {
        let mut i = 0;
        while let Some(item) = p.item(s, takeoff, i) {
            if unit.is_null() || item.unit_ptr() == unit {
                h.dereference(item.unit_ptr());
                h.set_clearance(item.unit_ptr(), false);
                p.remove_item(s, takeoff, i);
            } else {
                i += 1;
            }
        }
    }
}

/// `DropDeadPlanes` (0x54f033).
pub fn drop_dead_planes<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    for takeoff in [false, true] {
        let mut i = 0;
        while let Some(item) = p.item(s, takeoff, i) {
            if h.hit_points(item.unit_ptr()) <= 0 {
                h.dereference(item.unit_ptr());
                p.remove_item(s, takeoff, i);
            } else {
                i += 1;
            }
        }
    }
}

/// `QueueRequest` (0x54ea34): 0 queued, 7 no landing room, 3 an unknown airport or the used cargo over the maximum
/// (any kind but 0).
pub fn queue_request<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit, unit: Unit, kind: i32) -> i32 {
    let over = p.with(|a| !(a.used_cargo <= a.max_cargo));
    if over && kind != 0 {
        return 3;
    }
    let Some(s) = p.find(airport) else {
        return 3;
    };
    remove_from_entry(p, h, s, unit);
    let fits = if kind == 1 {
        let weight = h.weight(unit);
        room(p, h, s).wrapping_sub(weight) >= 0
    } else {
        true
    };
    if !fits {
        return 7;
    }
    let item = Item::new(unit, kind as u32);
    p.with(|a| {
        if kind == 1 {
            a.slots[s].landing.push_back(item);
        } else {
            a.slots[s].takeoff.push_back(item);
        }
    });
    h.set_clearance(unit, false);
    h.reference(unit);
    0
}

/// `GetFreeCargoWeight` (0x54eaf7): the airport's room, -1 when it is not listed.
pub fn free_cargo_weight<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) -> i32 {
    match p.find(airport) {
        Some(s) => room(p, h, s),
        None => -1,
    }
}

/// `RemoveFromTakeoffQueues` (0x54ec8c): the plane out of the first takeoff queue holding it, its clearance revoked.
pub fn remove_from_takeoff_queues<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) -> bool {
    let mut s = 0;
    while s < p.slot_count() {
        let mut i = 0;
        while let Some(item) = p.item(s, true, i) {
            if item.unit_ptr() == unit {
                h.set_clearance(unit, false);
                h.dereference(unit);
                p.remove_item(s, true, i);
                return true;
            }
            i += 1;
        }
        s += 1;
    }
    false
}

/// `ClearAirportQueue` (0x54ed30): the airport's idle departing planes of a kind (0 all, 1 fighters, 2 bombers,
/// 3 atomic bombers) out of its takeoff queue, its exiting unit cleared when it is one of them.
pub fn clear_airport_queue<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit, kind: i32) -> bool {
    let Some(s) = p.find(airport) else {
        return false;
    };
    let mut result = false;
    let mut matched = false;
    let mut i = 0;
    while let Some(item) = p.item(s, true, i) {
        match kind {
            0 => matched = true,
            1 => {
                let family = h.get(EE_UNITS_ATC_FAMILY, item.unit_ptr());
                matched =
                    family == FAMILY_AIRCRAFT || h.get(EE_UNITS_ATC_FAMILY, item.unit_ptr()) == FAMILY_SPACE_FIGHTER;
            }
            2 => matched = h.get(EE_UNITS_ATC_FAMILY, item.unit_ptr()) == FAMILY_BOMBER,
            3 => matched = h.get(EE_UNITS_ATC_FAMILY, item.unit_ptr()) == FAMILY_ATOMIC_BOMBER,
            _ => {}
        }
        if matched && h.get(EE_UNITS_ATC_COMMAND_TYPE, item.unit_ptr()) == ACTION_IDLE {
            h.set_clearance(item.unit_ptr(), false);
            h.dereference(item.unit_ptr());
            h.get2(EE_UNITS_ATC_RELEASE_EXITING, airport, item.unit_ptr());
            p.remove_item(s, true, i);
            matched = false;
            result = true;
        } else {
            i += 1;
        }
    }
    result
}

/// `Dump` (0x54f15d): the out-of-sync dump's lines.
pub fn dump<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) {
    let line = |h: &mut H, text: String| {
        let mut bytes = text.into_bytes();
        bytes.push(0);
        h.get(EE_UNITS_ATC_DUMP_LINE, bytes.as_mut_ptr() as Unit);
    };
    let (max, used) = p.with(|a| (a.max_cargo, a.used_cargo));
    line(h, format!("EEAirTrafficControl::DumpOOSInformation - The max cargo weight is {max}\n"));
    line(h, format!("EEAirTrafficControl::DumpOOSInformation - The used cargo weight is {used}\n"));
    let mut s = 0;
    while s < p.slot_count() {
        let id = h.unit_id(p.airport(s));
        line(h, format!("EEAirTrafficControl::DumpOOSInformation - The Airport {s} ID is #{id:08x}\n"));
        for (takeoff, name) in [(false, "Landing"), (true, "Takeoff")] {
            let mut i = 0;
            while let Some(item) = p.item(s, takeoff, i) {
                let id = h.unit_id(item.unit_ptr());
                let mut text = String::new();
                let _ = writeln!(
                    text,
                    "EEAirTrafficControl::DumpOOSInformation - The {name} Request {i} has a unit ID of #{id:08x} with a request of {}",
                    item.kind as i32
                );
                line(h, text);
                i += 1;
            }
        }
        s += 1;
    }
}

/// `GetCandidates` (0x54f32f): the other airports with free room, nearest (by squared tile distance) first.
pub fn candidates<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut s = 0;
    while s < p.slot_count() {
        let free = room(p, h, s);
        let other = p.airport(s);
        if !(free <= 0 || airport == other) {
            out.push(Candidate { airport: other, distance: tile_distance_squared(h, airport, other), free });
        }
        s += 1;
    }
    out.sort_by(|x, y| {
        if x.distance < y.distance {
            std::cmp::Ordering::Less
        } else if y.distance < x.distance {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    out
}

/// `EEUnit::GetTileDistanceSquared` (0x54f455): `(float)(dx * dx + dy * dy)` over the tiles.
pub fn tile_distance_squared<H: AtcHost + ?Sized>(h: &mut H, unit: Unit, other: Unit) -> f32 {
    let mut a = EeUnitsAtcIo::default();
    h.call(EE_UNITS_ATC_TILE, unit, std::ptr::null_mut(), &mut a);
    let mut b = EeUnitsAtcIo::default();
    h.call(EE_UNITS_ATC_TILE, other, std::ptr::null_mut(), &mut b);
    let dy = (a.b as i32).wrapping_sub(b.b as i32);
    let dx = (a.a as i32).wrapping_sub(b.a as i32);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as f32
}

/// `GetChecksum` (0x54f47d): the totals, the airports' ids and each queued plane's id plus its request.
pub fn checksum<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) -> i32 {
    let mut sum = p.with(|a| a.used_cargo.wrapping_add(a.max_cargo));
    let mut s = 0;
    while s < p.slot_count() {
        sum = sum.wrapping_add(h.unit_id(p.airport(s)) as i32);
        for takeoff in [false, true] {
            let mut i = 0;
            while let Some(item) = p.item(s, takeoff, i) {
                sum = sum.wrapping_add(h.unit_id(item.unit_ptr()).wrapping_add(item.kind) as i32);
                i += 1;
            }
        }
        s += 1;
    }
    sum
}

/// `GetQueueLength` (0x54f5fa): the airport's takeoff queue's length.
pub fn queue_length(p: AtcRef, airport: Unit) -> u32 {
    match p.find(airport) {
        Some(s) => p.with(|a| a.slots[s].takeoff.len() as u32),
        None => 0,
    }
}

/// `GetQueuePosition` (0x54f61c): the plane's place in its home airport's takeoff (0) or landing queue, or -1.
pub fn queue_position<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit, which: i32) -> i32 {
    let home = h.get(EE_UNITS_ATC_HOME_BASE, unit) as usize as Unit;
    p.with(|a| {
        for slot in &a.slots {
            if slot.airport_ptr() != home {
                continue;
            }
            let q = if which == 0 { &slot.takeoff } else { &slot.landing };
            if let Some(i) = q.iter().position(|item| item.unit_ptr() == unit) {
                return i as i32;
            }
        }
        -1
    })
}

/// `IsTakeOffDone` (0x54f6e9): outside the airport and, for air traffic type 1, at 5% of the cruise altitude above
/// it, else more than sqrt(6) away.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // the original's: a NaN height or distance counts as done
pub fn is_takeoff_done<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize, unit: Unit) -> bool {
    let airport = p.airport(s);
    let away = if h.get(EE_UNITS_ATC_AIR_TRAFFIC_TYPE, unit) == 1 {
        let z = h.location(unit).m[2][3];
        let cruise = h.cruise_altitude(unit);
        let base = h.location(airport).m[2][3];
        !(z < cruise * 0.05f32 + base)
    } else {
        let at = h.location(airport);
        let plane = h.location(unit);
        !(at.distance_squared_to(&plane) <= 6.0f32)
    };
    away && !h.in_container(unit)
}

/// `ReplaceUnits` (0x54f88d): each replaced aircraft's weight and queue entries to its replacement; a replacement
/// that is no aircraft leaves every queue.
pub fn replace_units<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, swaps: &[(Unit, Unit)]) {
    for &(old, new) in swaps {
        let old_aircraft = h.get(EE_UNITS_ATC_IS_AIRCRAFT, old) != 0;
        let new_aircraft = h.get(EE_UNITS_ATC_IS_AIRCRAFT, new) != 0;
        if old_aircraft {
            remove_cargo_weight(p, h, old);
        }
        if new_aircraft {
            add_cargo_weight(p, h, new);
        }
        if !old_aircraft {
            continue;
        }
        let mut s = 0;
        while s < p.slot_count() {
            if !new_aircraft {
                remove_from_entry(p, h, s, old);
                s += 1;
                continue;
            }
            for takeoff in [false, true] {
                let mut i = 0;
                while let Some(item) = p.item(s, takeoff, i) {
                    if item.unit_ptr() == old {
                        h.dereference(item.unit_ptr());
                        p.set_item_unit(s, takeoff, i, new);
                        h.reference(new);
                    }
                    i += 1;
                }
            }
            s += 1;
        }
    }
}

/// The first candidate with `needed` room.
fn first_with_room(candidates: &[Candidate], needed: i32) -> Option<Unit> {
    candidates.iter().find(|c| c.free >= needed).map(|c| c.airport)
}

/// `SendPlanesAway` (0x54fa2b): for a lost airport, its departing planes still low outside it die; each landing one
/// goes to the nearest airport with room, or dies.
pub fn send_planes_away<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    let airport = p.airport(s);
    let found = candidates(p, h, airport);
    let mut i = 0;
    while let Some(item) = p.item(s, true, i) {
        let z = h.location(item.unit_ptr()).m[2][3];
        let cruise = h.cruise_altitude(item.unit_ptr());
        if z < cruise * 0.35f32 && !h.in_container(item.unit_ptr()) && h.hit_points(item.unit_ptr()) > 0 {
            h.kill(item.unit_ptr());
        }
        i += 1;
    }
    let mut i = 0;
    while let Some(item) = p.item(s, false, i) {
        i += 1;
        if !(h.hit_points(item.unit_ptr()) > 0) {
            continue;
        }
        let needed = h.weight(item.unit_ptr());
        match first_with_room(&found, needed) {
            Some(target) => {
                h.get2(EE_UNITS_ATC_REROUTE, item.unit_ptr(), target);
            }
            None => h.kill(item.unit_ptr()),
        }
    }
}

/// The lost airport's removal (`RemoveAirport`'s and `Update`'s): its dead planes dropped, its capacity taken off,
/// its planes sent away and released, the airport dereferenced and its slot erased.
fn drop_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    let airport = p.airport(s);
    drop_dead_planes(p, h, s);
    let capacity = h.get(EE_UNITS_ATC_TRANSPORT_CAPACITY, airport) as i32;
    p.with(|a| a.max_cargo = a.max_cargo.wrapping_sub(capacity));
    send_planes_away(p, h, s);
    remove_from_entry(p, h, s, std::ptr::null_mut());
    h.dereference(airport);
    p.with(|a| {
        if s < a.slots.len() {
            a.slots.remove(s);
        }
    });
}

/// `RemoveAirport` (0x54fc4c): every slot of the airport dropped.
pub fn remove_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) {
    let mut s = 0;
    while s < p.slot_count() {
        if p.airport(s) == airport {
            drop_airport(p, h, s);
        } else {
            s += 1;
        }
    }
}

/// `RemovePlane` (0x54fcc1): the plane out of the given airport's queues.
pub fn remove_plane<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit, unit: Unit) {
    if let Some(s) = p.find(airport) {
        remove_from_entry(p, h, s, unit);
    }
}

/// `RepairPointers` (0x54fcf4): the loaded ids back to units (each referenced), the planes and airports that no
/// longer exist dropped.
pub fn repair_pointers<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) -> i32 {
    let resolve = |h: &mut H, id: Unit| -> Unit {
        let mut io = EeUnitsAtcIo { a: id as usize as u32 as i64, ..Default::default() };
        h.call(EE_UNITS_ATC_RESOLVE, std::ptr::null_mut(), std::ptr::null_mut(), &mut io) as usize as Unit
    };
    let mut s = 0;
    while s < p.slot_count() {
        let airport = resolve(h, p.airport(s));
        if airport.is_null() {
            p.with(|a| {
                a.slots.remove(s);
            });
            continue;
        }
        p.with(|a| a.slots[s].airport = UnitPtrHandle::from_ptr(airport.cast()));
        h.reference(airport);
        for takeoff in [false, true] {
            let mut i = 0;
            while let Some(item) = p.item(s, takeoff, i) {
                let unit = resolve(h, item.unit_ptr());
                if unit.is_null() {
                    p.remove_item(s, takeoff, i);
                } else {
                    p.set_item_unit(s, takeoff, i, unit);
                    h.reference(unit);
                    i += 1;
                }
            }
        }
        s += 1;
    }
    0
}

/// `FindNearestAirport` (0x55014c): the nearest other airport with room for the plane, or null (also with the used
/// cargo over the maximum).
pub fn find_nearest_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) -> Unit {
    let needed = h.weight(unit);
    if !p.with(|a| a.used_cargo <= a.max_cargo) {
        return std::ptr::null_mut();
    }
    let found = candidates(p, h, unit);
    first_with_room(&found, needed).unwrap_or(std::ptr::null_mut())
}

/// `Update` (0x5501d4): each airport's landings, then its takeoffs; a destroyed airport dropped.
pub fn update<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) {
    let mut s = 0;
    while s < p.slot_count() {
        let airport = p.airport(s);
        if h.hit_points(airport) > 0 {
            // UpdateLandings' flag: the original's always-false BlocksTakeoffs never sets it
            update_landings(p, h, s);
            update_takeoffs(p, h, s);
            s += 1;
        } else {
            drop_airport(p, h, s);
        }
    }
}

/// `UpdateLandings` (0x550277): the landing planes cleared in queue order, one the overfull airport cannot take
/// redirected or destroyed; the first landed or dead plane dropped, and there it stops.
pub fn update_landings<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) -> bool {
    let mut done = false;
    let mut i = 0;
    while !done {
        let Some(item) = p.item(s, false, i) else {
            break;
        };
        let unit = item.unit_ptr();
        let weight = h.weight(unit);
        if h.hit_points(unit) > 0 {
            if h.get(EE_UNITS_ATC_CLEARANCE, unit) == 0 {
                h.set_clearance(unit, true);
            }
            done = h.in_container(unit);
            if !done {
                if room(p, h, s) < weight.wrapping_neg() {
                    let found = candidates(p, h, p.airport(s));
                    match first_with_room(&found, weight) {
                        Some(target) => {
                            if queue_request(p, h, target, unit, 1) == 0 {
                                h.get2(EE_UNITS_ATC_REROUTE, unit, target);
                            } else {
                                h.kill(unit);
                            }
                        }
                        None => h.kill(unit),
                    }
                }
                i += 1;
                continue;
            }
        } else {
            done = true;
        }
        h.dereference(unit);
        p.remove_item(s, false, i);
    }
    done
}

/// `UpdateTakeoffs` (0x550487): the departing planes cleared in queue order, each that left or died dropped; false
/// at the first still leaving.
pub fn update_takeoffs<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) -> bool {
    let mut result = false;
    while let Some(item) = p.item(s, true, 0) {
        let unit = item.unit_ptr();
        if h.hit_points(unit) > 0 {
            if h.get(EE_UNITS_ATC_CLEARANCE, unit) == 0 {
                h.set_clearance(unit, true);
            }
            result = is_takeoff_done(p, h, s, unit);
        } else {
            result = true;
        }
        if !result {
            break;
        }
        h.dereference(unit);
        h.set_clearance(unit, false);
        p.remove_item(s, true, 0);
    }
    result
}

// ---- FFI

struct FfiHost {
    ctx: *mut c_void,
    f: EeUnitsAtcFn,
}

impl AtcHost for FfiHost {
    fn call(&mut self, op: i32, unit: Unit, other: Unit, io: &mut EeUnitsAtcIo) -> i64 {
        // the plain reads in place (atc_views.rs), the rest the C++ callback's
        if let Some(v) = crate::units::atc_views::view_call(op, unit, other, io) {
            return v;
        }
        match op {
            EE_UNITS_ATC_RELEASE_EXITING => {
                // the airport's exiting unit cleared when it is the dropped plane
                let exiting = exiting_unit_id(unit);
                if exiting != -1 {
                    let mut find = EeUnitsAtcIo { a: exiting, ..Default::default() };
                    if self.ffi(EE_UNITS_ATC_FIND_PASSENGER, unit, std::ptr::null_mut(), &mut find) as usize
                        == other as usize
                    {
                        self.ffi(EE_UNITS_ATC_CLEAR_EXITING, unit, std::ptr::null_mut(), io);
                    }
                }
                0
            }
            EE_UNITS_ATC_REROUTE => {
                self.ffi(EE_UNITS_ATC_SET_HOME_BASE, unit, other, io);
                self.ffi(EE_UNITS_ATC_REQUEST_LANDING, unit, other, io);
                self.ffi(EE_UNITS_ATC_ACTION_CHANGED, unit, other, io);
                0
            }
            _ => self.ffi(op, unit, other, io),
        }
    }
}

impl FfiHost {
    fn ffi(&mut self, op: i32, unit: Unit, other: Unit, io: &mut EeUnitsAtcIo) -> i64 {
        (self.f)(self.ctx as usize, op, [unit as usize as u64, other as usize as u64], io)
    }
}

/// The airport's `mExitingUnitID` (a live complex unit's record).
fn exiting_unit_id(unit: Unit) -> i64 {
    crate::units::rec::with_unit(unit as u64, |u| u.complex.mExitingUnitID as i64).unwrap_or(-1)
}

/// The host every control calls, given by the first `ee_units_atc_new` (the game's: [`ee_units_atc_new_game`]).
static HOST: std::sync::OnceLock<EeUnitsAtcFn> = std::sync::OnceLock::new();

/// The registered host with a null context.
fn host() -> FfiHost {
    FfiHost { ctx: std::ptr::null_mut(), f: *HOST.get().expect("ee_units_atc: no host (ee_units_atc_new)") }
}

/// A new, empty air traffic control; `f` is the host all controls call (the first one given is kept).
pub fn ee_units_atc_new(f: EeUnitsAtcFn) -> AtcId {
    let _ = HOST.set(f);
    alloc_atc(EeUnitsAtc::default())
}

/// A new, empty air traffic control over the game's host (`EEPlayer::Reset`'s four).
#[cfg(not(test))]
pub fn ee_units_atc_new_game() -> AtcId {
    ee_units_atc_new(game::host)
}

/// The game's host (were Physics Thread/EEAirTrafficControl.cpp's `EEATCHost`): the units' world calls, each the
/// original statement. A call may come back into the same control (a plane's Kill takes its weight off the used
/// cargo; a rerouted plane's ActionChanged queues it at its new airport): the state is borrowed anew around each.
/// cbindgen:ignore
#[cfg(not(test))]
mod game {
    use super::*;
    use crate::units::cu_body::game::ee_units_cu_body as cu_body;
    use crate::units::cu_world::{EE_UNITS_CU_DO_FIND_PASSENGER, EE_UNITS_CU_DO_SET_HOME_BASE};

    /// `kActionRequestLanding`
    const ACTION_REQUEST_LANDING: i64 = 1021;

    /// `unit->GetUnitClass()`
    fn class_of(unit: *mut c_void) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(crate::units::rec::unit_class_handle(unit as u64) as usize)
    }

    pub(super) fn host(ctx: usize, op: i32, units: [u64; 2], io: &mut EeUnitsAtcIo) -> i64 {
        let [unit_h, other_h] = units;
        let unit = core::ptr::with_exposed_provenance_mut::<c_void>(unit_h as usize);
        let other = core::ptr::with_exposed_provenance_mut::<c_void>(other_h as usize);
        match op {
            EE_UNITS_ATC_REFERENCE => crate::units::cu_fwd_view::add_unit_ref(unit_h),
            EE_UNITS_ATC_DEREFERENCE => crate::units::cu_fwd_view::release_unit_ref(unit_h),
            EE_UNITS_ATC_SET_CLEARANCE => {
                crate::units::rec::with_unit_mut(unit_h, |u| u.complex.mIsClearanceGranted = io.a != 0);
            }
            EE_UNITS_ATC_FIND_PASSENGER => {
                return cu_body(EE_UNITS_CU_DO_FIND_PASSENGER, unit, io.a as u32 as i64, 0, 0);
            }
            // `SetExitingUnitID(-1)`: written when it differs
            EE_UNITS_ATC_CLEAR_EXITING => {
                crate::units::rec::with_unit_mut(unit_h, |u| {
                    if u.complex.mExitingUnitID != -1 {
                        u.complex.mExitingUnitID = -1;
                    }
                });
            }
            EE_UNITS_ATC_KILL => {
                crate::units::unit_calls::game::ee_units_unit_call(
                    crate::units::unit_calls::EE_UNITS_VC_KILL,
                    unit,
                    1,
                    0,
                    0,
                    0,
                );
            }
            EE_UNITS_ATC_SET_HOME_BASE => {
                cu_body(EE_UNITS_CU_DO_SET_HOME_BASE, unit, other as usize as i64, 0, 0);
            }
            EE_UNITS_ATC_REQUEST_LANDING => {
                cu_body(crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION, unit, ACTION_REQUEST_LANDING, 0, 0);
            }
            EE_UNITS_ATC_ACTION_CHANGED => {
                crate::units::uck_kinds::game::ee_units_uck_call(
                    crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED,
                    class_of(unit),
                    unit,
                    0,
                    0,
                    0,
                    0.0,
                );
            }
            EE_UNITS_ATC_RESOLVE => return crate::world::game_hooks::world_complex(io.a as u32) as i64,
            EE_UNITS_ATC_DUMP_LINE => {
                // SAFETY: `unit_h` is a NUL-terminated C string and `ctx` is a live `FILE*`
                unsafe {
                    libc::fputs(unit as *const std::ffi::c_char, core::ptr::with_exposed_provenance_mut(ctx));
                }
            }
            _ => {}
        }
        0
    }
}

/// The destructor's body over the registered host (every queued plane and airport released), then the state
/// removed from the arena. A control that is gone does nothing.
pub fn delete(id: AtcId) {
    if crate::world::game_hooks::with_world(|w| w.atcs().get(id).is_none()) {
        return;
    }
    destroy(AtcRef(id), &mut host());
    crate::world::game_hooks::with_world_mut(|w| w.atcs_mut().remove(id));
}

// ---- internal methods over the registered host

pub fn host_add_cargo_weight(p: AtcId, unit: Unit) {
    add_cargo_weight(AtcRef(p), &mut host(), unit);
}
pub fn host_remove_cargo_weight(p: AtcId, unit: Unit) {
    remove_cargo_weight(AtcRef(p), &mut host(), unit);
}
pub fn host_add_airport(p: AtcId, airport: Unit) {
    add_airport(AtcRef(p), &mut host(), airport);
}
pub fn host_queue_request(p: AtcId, airport: Unit, unit: Unit, kind: i32) -> i32 {
    queue_request(AtcRef(p), &mut host(), airport, unit, kind) as i32
}
pub fn host_free_cargo_weight(p: AtcId, airport: Unit) -> i32 {
    free_cargo_weight(AtcRef(p), &mut host(), airport) as i32
}
pub fn host_remove_from_takeoff_queues(p: AtcId, unit: Unit) -> bool {
    remove_from_takeoff_queues(AtcRef(p), &mut host(), unit)
}
pub fn host_clear_airport_queue(p: AtcId, airport: Unit, kind: i32) -> bool {
    clear_airport_queue(AtcRef(p), &mut host(), airport, kind)
}
pub fn host_queue_length(p: AtcId, airport: Unit) -> u32 {
    queue_length(AtcRef(p), airport) as u32
}
pub fn host_queue_position(p: AtcId, unit: Unit, which: i32) -> i32 {
    queue_position(AtcRef(p), &mut host(), unit, which) as i32
}
pub fn host_remove_plane(p: AtcId, airport: Unit, unit: Unit) {
    remove_plane(AtcRef(p), &mut host(), airport, unit);
}
pub fn host_repair_pointers(p: AtcId) -> i32 {
    repair_pointers(AtcRef(p), &mut host()) as i32
}
pub fn host_find_nearest_airport(p: AtcId, unit: Unit) -> Unit {
    find_nearest_airport(AtcRef(p), &mut host(), unit)
}
pub fn host_update(p: AtcId) {
    update(AtcRef(p), &mut host());
}

// ---- external C ABI entry points

/// `RemoveAirport(airport)` (the airport is gone)
pub fn ee_units_atc_remove_airport(p: AtcId, airport: Unit) {
    remove_airport(AtcRef(p), &mut host(), airport);
}
/// `GetChecksum()` (the out-of-sync checksum)
pub fn ee_units_atc_checksum(p: AtcId) -> i32 {
    checksum(AtcRef(p), &mut host()) as i32
}
/// `Dump(file)`: the lines go to the host's `DUMP_LINE` with `file` as its context (the host's `FILE*`)
pub fn ee_units_atc_dump(p: AtcId, file: *mut c_void) {
    let mut h = host();
    h.ctx = file;
    dump(AtcRef(p), &mut h);
}
/// `ReplaceUnits`: (old, new) pairs (the physics' `EEPUnitSwap`s)
pub fn ee_units_atc_replace(p: AtcId, swaps: &[(Unit, Unit)]) {
    replace_units(AtcRef(p), &mut host(), swaps);
}

/// The units' tiles in place (`mTileX`, `mTileY`: the `RTSUnit` record), for [`tile_distance_squared`] alone.
#[cfg(not(test))]
struct Tiles;

#[cfg(not(test))]
impl AtcHost for Tiles {
    fn call(&mut self, op: i32, unit: Unit, _other: Unit, io: &mut EeUnitsAtcIo) -> i64 {
        if op == EE_UNITS_ATC_TILE {
            crate::units::rec::with_unit(unit as u64, |u| {
                io.a = u.rts.mTileX as _;
                io.b = u.rts.mTileY as _;
            });
        }
        0
    }
}

/// `EEUnit::GetTileDistanceSquared(other)`.
#[cfg(not(test))]
pub fn unit_tile_distance_squared(unit: Unit, other: Unit) -> f32 {
    tile_distance_squared(&mut Tiles, unit, other)
}

impl EeUnitsAtc {
    /// The maximum (0) or the used (1) air cargo.
    pub fn cargo(&self, which: i32) -> i32 {
        if which == 0 {
            self.max_cargo
        } else {
            self.used_cargo
        }
    }

    /// The number of airports.
    pub fn slot_count(&self) -> u32 {
        self.slots.len() as u32
    }

    /// Airport `index` (null past the end).
    pub fn slot_airport(&self, index: u32) -> *mut c_void {
        self.slots.get(index as usize).map_or(std::ptr::null_mut(), Slot::airport_ptr)
    }
}

#[cfg(test)]
#[path = "atc_tests.rs"]
mod tests;
