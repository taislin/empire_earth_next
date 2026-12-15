//! `EEAirTrafficControl` whole (0x54e839..0x551c28; RUST_PLAN R5b.4, the thirtieth round): one per player and air
//! traffic type, the airports its planes are routed to, each with a landing and a takeoff queue, and the player's air
//! cargo totals. Each control lives in the World's ATC arena. Each airport and queued
//! plane holds one unit reference while listed. Load and save are in atc_save.rs.
//!
//! Killing or rerouting a plane can reenter its controller. No borrow of a controller
//! survives a call to the units. Walk its queues by index and recheck their lengths.
//!
//! Kept quirks: `QueueRequest` refuses every non-zero kind while the used cargo is over the maximum; an airport's
//! room counts a landing plane not yet inside and a departing one still inside; `ClearAirportQueue` matches the
//! families of kinds 1-3 and only idle planes; `UpdateLandings` stops at the first plane that landed or died and
//! never lets a landing block the takeoffs (the original's always-false test); a lost airport's departing planes
//! low outside it die, its landing ones go to the nearest airport with room or die. The candidates' sort is stable
//! (the original's `std::sort` sorted its few candidates by insertion, which keeps equal distances in order).

#![allow(clippy::unnecessary_cast)]

use super::{player::PlayerMutation, step::UnitStep};
use crate::ids::AtcId;
use crate::units::player_objects::UnitPtrHandle;
use ee_base::math::types::GeTransformation;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt::Write as _;

/// Allocates a new `EeUnitsAtc` in [`World`](crate::world::World)'s ATC arena and returns its id.
#[cfg(test)]
pub(crate) fn alloc_atc(state: EeUnitsAtc) -> AtcId {
    crate::world::game_hooks::with_world_mut(|w| w.atcs_mut().insert(state))
}

/// Borrows the live `EeUnitsAtc` `id` (None when it is gone).
#[cfg(test)]
pub(super) fn with_atc<R>(id: AtcId, f: impl FnOnce(&EeUnitsAtc) -> R) -> Option<R> {
    crate::world::game_hooks::with_world(|w| w.atcs().get(id).map(f))
}

/// Traffic types are one-based. The player may still be in a staging
/// slot during construction or teardown, so resolve its published handle.
pub(super) fn controller(world: &crate::World, unit: &crate::world::Unit, kind: i64) -> Option<AtcId> {
    let player = world.player_by_handle(world.player_handle(unit.rts.mPlayer?))?;
    let index = usize::try_from(kind.checked_sub(1)?).ok()?;
    *player.objects.mAirTraffic.get(index)?
}

/// Resolve a single slot and the aircraft's container together. Setting a
/// home can change both, so the next slot needs a new snapshot.
pub(super) fn airport_slot(world: &crate::World, control: AtcId, index: u32, aircraft: u64) -> Option<(u64, u64)> {
    let slot = world.atcs().get(control)?.slots.get(index as usize)?;
    let container = world.units().get_by_handle(aircraft).and_then(|u| u.complex.mContainer);
    Some((slot.airport_ptr() as u64, world.units().handle_of_opt(container)))
}

/// A complex unit handle, or its saved id between load and `RepairPointers`.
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
    /// Both queues are read-only while accounting for the airport's
    /// cargo. Resolve a plane's weight only when it changes the balance.
    pub(super) fn room(&self, mut free: i32, in_cargo: impl Fn(Unit) -> bool, weight: impl Fn(Unit) -> i32) -> i32 {
        for item in &self.landing {
            if !in_cargo(item.unit_ptr()) {
                free = free.wrapping_sub(weight(item.unit_ptr()));
            }
        }
        for item in &self.takeoff {
            if in_cargo(item.unit_ptr()) {
                free = free.wrapping_add(weight(item.unit_ptr()));
            }
        }
        free
    }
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

impl EeUnitsAtc {
    fn remove_item(&mut self, s: usize, takeoff: bool, i: usize) {
        if let Some(slot) = self.slots.get_mut(s) {
            let q = if takeoff { &mut slot.takeoff } else { &mut slot.landing };
            q.remove(i);
        }
    }
}

/// A candidate airport for a reroute (`EEATCCandidate`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub airport: Unit,
    pub distance: f32,
    pub free: i32,
}

// the families and the command `ClearAirportQueue` tests (ee/EEUnitKind.h, ee/EEUnit.h)
const FAMILY_AIRCRAFT: i64 = 5;
const FAMILY_SPACE_FIGHTER: i64 = 0x39;
const FAMILY_BOMBER: i64 = 0x14;
const FAMILY_ATOMIC_BOMBER: i64 = 0x2a;
const ACTION_IDLE: i64 = 5000;

/// Queue decisions access only the supplied simulation records. The live
/// implementation must not reenter the controller or invoke a unit action.
pub trait PlaneRecords {
    fn capacity(&self, world: &crate::World, unit: Unit) -> i32;
    fn tile(&self, world: &crate::World, unit: Unit) -> (i64, i64);
    fn home_base(&self, world: &crate::World, unit: Unit) -> Unit;
    fn in_container(&self, world: &crate::World, unit: Unit) -> bool;
    fn position(&self, world: &crate::World, unit: Unit) -> [f32; 3];
    fn location(&self, world: &crate::World, unit: Unit) -> GeTransformation {
        let [x, y, z] = self.position(world, unit);
        let mut t = GeTransformation::default();
        t.m[0][3] = x;
        t.m[1][3] = y;
        t.m[2][3] = z;
        t
    }
    fn traffic_type(&self, world: &crate::World, unit: Unit) -> i64;
    fn cruise_altitude(&self, world: &crate::World, unit: Unit) -> f32;
    fn hit_points(&self, world: &crate::World, unit: Unit) -> i32;
    fn command_type(&self, world: &crate::World, unit: Unit) -> i64;
    fn family(&self, world: &crate::World, unit: Unit) -> i64;
    fn is_aircraft(&self, world: &crate::World, unit: Unit) -> bool;
    fn unit_id(&self, world: &crate::World, unit: Unit) -> u32;
    fn weight(&self, world: &crate::World, unit: Unit) -> i32;
    fn slot_room(&self, world: &crate::World, slot: &Slot) -> i32;
    /// Clear the matching passenger after a plane's last reference callback.
    fn release_exiting(&mut self, world: &mut crate::World, airport: Unit, plane: Unit);
    /// Revocation also applies to dying planes and never grants clearance.
    fn set_clearance(&mut self, units: &mut crate::world::Units, unit: Unit, requested: bool) -> bool;
}

/// Unit actions which may reenter the controller run between queue decisions.
pub trait AtcHost: PlaneRecords {
    fn reference(&mut self, unit: Unit);
    fn dereference(&mut self, unit: Unit);
    fn kill(&mut self, unit: Unit);
    fn reroute(&mut self, plane: Unit, target: Unit);
    fn resolve(&mut self, id: u32) -> Unit;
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
    #[cfg(test)]
    pub(crate) fn with<R>(self, f: impl FnOnce(&mut EeUnitsAtc) -> R) -> R {
        crate::world::game_hooks::with_world_mut(|w| f(self.control_mut(w)))
    }
    fn control(self, world: &crate::World) -> &EeUnitsAtc {
        world.atcs().get(self.0).expect("live AtcId")
    }
    fn control_mut(self, world: &mut crate::World) -> &mut EeUnitsAtc {
        world.atcs_mut().get_mut(self.0).expect("live AtcId")
    }
    /// Dereference can change the queue. Revoke the original plane's clearance
    /// and remove the item now occupying this index, in that order.
    fn revoke_and_remove(
        self,
        planes: &mut (impl PlaneRecords + ?Sized),
        unit: Unit,
        s: usize,
        takeoff: bool,
        i: usize,
    ) {
        UnitStep::live(unit as u64, |step| {
            planes.set_clearance(step.world.units_mut(), step.handle as Unit, false);
            self.control_mut(step.world).remove_item(s, takeoff, i);
        })
    }
    #[cfg(test)]
    fn slot_count(self) -> usize {
        self.with(|a| a.slots.len())
    }
    fn airport(self, s: usize) -> Unit {
        SlotAt(self, s).apply().expect("airport slot")
    }
    fn find(self, airport: Unit, require_capacity: bool) -> Option<usize> {
        UnitStep::live(airport as u64, |step| {
            let a = self.control(step.world);
            if require_capacity && a.used_cargo > a.max_cargo {
                return None;
            }
            a.slots.iter().position(|slot| slot.airport_ptr() as u64 == step.handle)
        })
    }
    fn item(self, s: usize, takeoff: bool, i: usize) -> Option<Item> {
        QueueEntry { p: self, s, takeoff, i }.apply()
    }
    fn remove_item(self, s: usize, takeoff: bool, i: usize) {
        QueueEdit::Remove(QueueEntry { p: self, s, takeoff, i }).apply()
    }
    fn set_item_unit(self, s: usize, takeoff: bool, i: usize, unit: Unit) {
        QueueEdit::Replace(QueueEntry { p: self, s, takeoff, i }, unit).apply()
    }
}

// A reference callback can add or remove entries. Use the original
// generation and resolve the cursor anew on every continuation.
struct SlotAt(AtcRef, usize);
impl PlayerMutation for SlotAt {
    type Output = Option<Unit>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        self.0.control(world).slots.get(self.1).map(Slot::airport_ptr)
    }
}
struct QueueEntry {
    p: AtcRef,
    s: usize,
    takeoff: bool,
    i: usize,
}
impl PlayerMutation for QueueEntry {
    type Output = Option<Item>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let slot = self.p.control(world).slots.get(self.s)?;
        let q = if self.takeoff { &slot.takeoff } else { &slot.landing };
        q.get(self.i).copied()
    }
}
enum QueueEdit {
    Remove(QueueEntry),
    Replace(QueueEntry, Unit),
    DropSlot(AtcRef, usize),
    RestoreAirport(AtcRef, usize, Unit),
}
impl PlayerMutation for QueueEdit {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        match self {
            Self::Remove(e) => e.p.control_mut(world).remove_item(e.s, e.takeoff, e.i),
            Self::Replace(e, unit) => {
                let slot = &mut e.p.control_mut(world).slots[e.s];
                let q = if e.takeoff { &mut slot.takeoff } else { &mut slot.landing };
                q[e.i].unit = UnitPtrHandle::from_ptr(unit.cast());
            }
            Self::DropSlot(p, s) => {
                let a = p.control_mut(world);
                if s < a.slots.len() {
                    a.slots.remove(s);
                }
            }
            Self::RestoreAirport(p, s, airport) => {
                p.control_mut(world).slots[s].airport = UnitPtrHandle::from_ptr(airport.cast())
            }
        }
    }
}
pub(super) struct RestoreControl(pub AtcId, pub EeUnitsAtc);
impl PlayerMutation for RestoreControl {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        *AtcRef(self.0).control_mut(world) = self.1;
    }
}

struct ReleaseQueues(AtcRef, usize);
impl PlayerMutation for ReleaseQueues {
    type Output = Unit;
    fn apply_in(self, world: &mut crate::World) -> Unit {
        let slot = &mut self.0.control_mut(world).slots[self.1];
        slot.landing.clear();
        slot.takeoff.clear();
        slot.airport_ptr()
    }
}

// ---- the bodies

/// The destructor (0x54e8d3): every queued plane and every airport dereferenced, the airports dropped.
#[cfg(test)]
pub fn destroy<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) {
    let mut s = 0;
    while s < p.slot_count() {
        release_slot(p, h, s);
        s += 1;
    }
    p.with(|a| a.slots.clear());
}

fn release_slot<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    for takeoff in [true, false] {
        let mut i = 0;
        while let Some(item) = p.item(s, takeoff, i) {
            h.dereference(item.unit_ptr());
            i += 1;
        }
    }
    let airport = ReleaseQueues(p, s).apply();
    h.dereference(airport);
}

/// `AddCargoWeight` (0x54e9a8).
pub fn add_cargo_weight<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) {
    UnitStep::live(unit as u64, |step| {
        let weight = h.weight(step.world, step.handle as Unit);
        let a = p.control_mut(step.world);
        a.used_cargo = a.used_cargo.wrapping_add(weight);
    });
}

/// `RemoveCargoWeight` (0x54fc39).
pub fn remove_cargo_weight<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) {
    UnitStep::live(unit as u64, |step| {
        let weight = h.weight(step.world, step.handle as Unit);
        let a = p.control_mut(step.world);
        a.used_cargo = a.used_cargo.wrapping_sub(weight);
    });
}

/// `AddAirport` (0x54e9bb): a slot with empty queues, the airport referenced, its capacity added.
pub fn add_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) {
    h.reference(airport);
    UnitStep::live(airport as u64, |step| {
        p.control_mut(step.world).slots.push(Slot::new(step.handle as Unit));
        let capacity = h.capacity(step.world, step.handle as Unit);
        let a = p.control_mut(step.world);
        a.max_cargo = a.max_cargo.wrapping_add(capacity);
    });
}

/// `RemoveFromEntry` (0x54eed0): the plane (every plane when null) out of slot `s`'s queues, its clearance revoked.
pub fn remove_from_entry<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize, unit: Unit) {
    for takeoff in [false, true] {
        let mut i = 0;
        while let Some(item) = p.item(s, takeoff, i) {
            if unit.is_null() || item.unit_ptr() == unit {
                h.dereference(item.unit_ptr());
                p.revoke_and_remove(h, item.unit_ptr(), s, takeoff, i);
            } else {
                i += 1;
            }
        }
    }
}

/// Scan as far as the first change, then release the records so the
/// dereference can reenter. Resume at that same index after removal.
struct DeadPlane<'a, H: ?Sized>(QueueEntry, &'a H);
impl<H: PlaneRecords + ?Sized> PlayerMutation for DeadPlane<'_, H> {
    type Output = Option<(usize, Unit)>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let Self(e, h) = self;
        let slot = e.p.control(world).slots.get(e.s)?;
        let q = if e.takeoff { &slot.takeoff } else { &slot.landing };
        q.iter()
            .enumerate()
            .skip(e.i)
            .find(|(_, item)| h.hit_points(world, item.unit_ptr()) <= 0)
            .map(|(i, item)| (i, item.unit_ptr()))
    }
}

pub fn drop_dead_planes<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    for takeoff in [false, true] {
        let mut i = 0;
        while let Some((idx, unit)) = DeadPlane(QueueEntry { p, s, takeoff, i }, &*h).apply() {
            h.dereference(unit);
            p.remove_item(s, takeoff, idx);
            i = idx;
        }
    }
}

/// `QueueRequest` (0x54ea34): 0 queued, 7 no landing room, 3 an unknown airport or the used cargo over the maximum
/// (any kind but 0).
pub fn queue_request<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit, unit: Unit, kind: i32) -> i32 {
    let Some(s) = p.find(airport, kind != 0) else {
        return 3;
    };
    remove_from_entry(p, h, s, unit);
    let queued = UnitStep::live(unit as u64, |step| {
        let world = step.world;
        let unit = step.handle as Unit;
        if kind == 1 {
            let weight = h.weight(world, unit);
            let slot = &p.control(world).slots[s];
            if h.slot_room(world, slot).wrapping_sub(weight) < 0 {
                return false;
            }
        }
        let item = Item::new(unit, kind as u32);
        let slot = &mut p.control_mut(world).slots[s];
        if kind == 1 {
            slot.landing.push_back(item);
        } else {
            slot.takeoff.push_back(item);
        }
        h.set_clearance(world.units_mut(), unit, false);
        true
    });
    if !queued {
        return 7;
    }
    h.reference(unit);
    0
}

/// `GetFreeCargoWeight` (0x54eaf7): the airport's room, -1 when it is not listed.
pub fn free_cargo_weight<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) -> i32 {
    UnitStep::live(airport as u64, |UnitStep { world, handle, .. }| {
        p.control(world)
            .slots
            .iter()
            .find(|s| s.airport_ptr() as u64 == handle)
            .map_or(-1, |slot| h.slot_room(world, slot))
    })
}

/// `RemoveFromTakeoffQueues` (0x54ec8c): the plane out of the first takeoff queue holding it, its clearance revoked.
pub fn remove_from_takeoff_queues<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit) -> bool {
    let found = UnitStep::live(unit as u64, |step| {
        let world = step.world;
        let unit = step.handle as Unit;
        let slots = &p.control(world).slots;
        let pos = slots
            .iter()
            .enumerate()
            .find_map(|(s, slot)| slot.takeoff.iter().position(|item| item.unit_ptr() == unit).map(|i| (s, i)))?;
        h.set_clearance(world.units_mut(), unit, false);
        Some(pos)
    });
    let Some((s, i)) = found else {
        return false;
    };
    h.dereference(unit);
    p.remove_item(s, true, i);
    true
}

struct ClearIdle<'a, H: ?Sized> {
    p: AtcRef,
    s: usize,
    start: usize,
    kind: i32,
    h: &'a mut H,
}
impl<H: PlaneRecords + ?Sized> PlayerMutation for ClearIdle<'_, H> {
    type Output = Option<(usize, Unit)>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let Self { p, s, start, kind, h } = self;
        let slot = p.control(world).slots.get(s)?;
        for (i, item) in slot.takeoff.iter().enumerate().skip(start) {
            let unit = item.unit_ptr();
            let matched = match kind {
                0 => true,
                1 => matches!(h.family(world, unit), FAMILY_AIRCRAFT | FAMILY_SPACE_FIGHTER),
                2 => h.family(world, unit) == FAMILY_BOMBER,
                3 => h.family(world, unit) == FAMILY_ATOMIC_BOMBER,
                _ => false,
            };
            if matched && h.command_type(world, unit) == ACTION_IDLE {
                h.set_clearance(world.units_mut(), unit, false);
                return Some((i, unit));
            }
        }
        None
    }
}

/// Reacquire the controller only after dereferencing the plane. The callback
/// can replace its queue or the passenger currently leaving the airport.
struct FinishDeparture<'a, H: ?Sized> {
    h: &'a mut H,
    airport: Unit,
    plane: Unit,
    entry: QueueEntry,
}
impl<H: PlaneRecords + ?Sized> PlayerMutation for FinishDeparture<'_, H> {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        self.h.release_exiting(world, self.airport, self.plane);
        QueueEdit::Remove(self.entry).apply_in(world);
    }
}

/// Clear idle departures by family, preserving release order at each callback.
pub fn clear_airport_queue<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit, kind: i32) -> bool {
    let Some(s) = p.find(airport, false) else {
        return false;
    };
    let mut result = false;
    let mut start = 0;
    while let Some((i, unit)) = (ClearIdle { p, s, start, kind, h }).apply() {
        h.dereference(unit);
        FinishDeparture { h, airport, plane: unit, entry: QueueEntry { p, s, takeoff: true, i } }.apply();
        result = true;
        start = i;
    }
    result
}

struct CargoTotals(AtcRef);
impl PlayerMutation for CargoTotals {
    type Output = (i32, i32);
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let a = self.0.control(world);
        (a.max_cargo, a.used_cargo)
    }
}

struct DumpAirport<'a, H: ?Sized>(SlotAt, &'a H);
impl<H: PlaneRecords + ?Sized> PlayerMutation for DumpAirport<'_, H> {
    type Output = Option<u32>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let airport = self.0.apply_in(world)?;
        Some(self.1.unit_id(world, airport))
    }
}
struct DumpRequest<'a, H: ?Sized>(QueueEntry, &'a H);
impl<H: PlaneRecords + ?Sized> PlayerMutation for DumpRequest<'_, H> {
    type Output = Option<(u32, u32)>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let item = self.0.apply_in(world)?;
        Some((self.1.unit_id(world, item.unit_ptr()), item.kind))
    }
}

/// `Dump` (0x54f15d): the out-of-sync dump's lines.
pub fn dump<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, mut line: impl FnMut(String)) {
    let (max, used) = CargoTotals(p).apply();
    line(format!("EEAirTrafficControl::DumpOOSInformation - The max cargo weight is {max}\n"));
    line(format!("EEAirTrafficControl::DumpOOSInformation - The used cargo weight is {used}\n"));
    let mut s = 0;
    while let Some(id) = DumpAirport(SlotAt(p, s), &*h).apply() {
        line(format!("EEAirTrafficControl::DumpOOSInformation - The Airport {s} ID is #{id:08x}\n"));
        for (takeoff, name) in [(false, "Landing"), (true, "Takeoff")] {
            let mut i = 0;
            while let Some((id, kind)) = DumpRequest(QueueEntry { p, s, takeoff, i }, &*h).apply() {
                let mut text = String::new();
                let _ = writeln!(
                    text,
                    "EEAirTrafficControl::DumpOOSInformation - The {name} Request {i} has a unit ID of #{id:08x} with a request of {}",
                    kind as i32
                );
                line(text);
                i += 1;
            }
        }
        s += 1;
    }
}

/// `GetCandidates` (0x54f32f): the other airports with free room, nearest (by squared tile distance) first.
pub fn candidates<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) -> Vec<Candidate> {
    UnitStep::live(airport as u64, |UnitStep { world, handle, .. }| {
        p.control(world).candidates_in(world, h, handle as Unit)
    })
}

impl EeUnitsAtc {
    fn candidates_in(&self, world: &crate::World, h: &(impl PlaneRecords + ?Sized), airport: Unit) -> Vec<Candidate> {
        let mut out = Vec::new();
        for slot in &self.slots {
            let free = h.slot_room(world, slot);
            let other = slot.airport_ptr();
            if free > 0 && airport != other {
                let distance = tile_distance_squared(h.tile(world, airport), h.tile(world, other));
                out.push(Candidate { airport: other, distance, free });
            }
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
}

/// `EEUnit::GetTileDistanceSquared` (0x54f455): `(float)(dx * dx + dy * dy)` over the tiles.
fn tile_distance_squared((ax, ay): (i64, i64), (bx, by): (i64, i64)) -> f32 {
    let dy = (ay as i32).wrapping_sub(by as i32);
    let dx = (ax as i32).wrapping_sub(bx as i32);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as f32
}

impl EeUnitsAtc {
    /// Sum the cargo totals, airport IDs and each queued plane's ID plus request.
    fn checksum_with(&self, id: impl Fn(UnitPtrHandle) -> u32) -> u32 {
        let mut sum = (self.used_cargo as u32).wrapping_add(self.max_cargo as u32);
        for slot in &self.slots {
            sum = sum.wrapping_add(id(slot.airport));
            for item in slot.landing.iter().chain(&slot.takeoff) {
                sum = sum.wrapping_add(id(item.unit)).wrapping_add(item.kind);
            }
        }
        sum
    }

    pub(super) fn checksum(&self, world: &crate::World) -> u32 {
        self.checksum_with(|handle| {
            world
                .units()
                .get_by_handle(handle.raw() as u64)
                .filter(|unit| unit.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
                .map_or(0, |unit| unit.rts.mUnitID)
        })
    }
}

impl EeUnitsAtc {
    /// The airport's takeoff queue length.
    pub(super) fn queue_length(&self, airport: u64) -> u32 {
        self.slots.iter().find(|s| s.airport_ptr() as u64 == airport).map_or(0, |slot| slot.takeoff.len() as u32)
    }
}

#[derive(Clone, Copy)]
pub enum AirportQueue {
    Takeoff,
    Landing,
}

/// Position in the requested queue at the plane's home airport, or -1.
pub fn queue_position<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, unit: Unit, queue: AirportQueue) -> i32 {
    UnitStep::live(unit as u64, |UnitStep { world, handle, .. }| {
        let a = p.control(world);
        let unit = handle as Unit;
        let home = h.home_base(world, unit);
        for slot in &a.slots {
            if slot.airport_ptr() != home {
                continue;
            }
            let q = match queue {
                AirportQueue::Takeoff => &slot.takeoff,
                AirportQueue::Landing => &slot.landing,
            };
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
fn takeoff_done(world: &crate::World, h: &(impl PlaneRecords + ?Sized), airport: Unit, unit: Unit) -> bool {
    let away = if h.traffic_type(world, unit) == 1 {
        let z = h.location(world, unit).m[2][3];
        let cruise = h.cruise_altitude(world, unit);
        let base = h.location(world, airport).m[2][3];
        !(z < cruise * 0.05f32 + base)
    } else {
        let at = h.location(world, airport);
        let plane = h.location(world, unit);
        !(at.distance_squared_to(&plane) <= 6.0f32)
    };
    away && !h.in_container(world, unit)
}

/// `ReplaceUnits` (0x54f88d): each replaced aircraft's weight and queue entries to its replacement; a replacement
/// that is no aircraft leaves every queue.
pub fn replace_units<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, swaps: &[(u64, u64)]) {
    for &(old, new) in swaps {
        let (old, new) = (old as Unit, new as Unit);
        let (old_aircraft, new_aircraft) = UnitStep::live(old as u64, |step| {
            let old = step.handle as Unit;
            let world = step.world;
            let was = h.is_aircraft(world, old);
            let now = h.is_aircraft(world, new);
            if was {
                let weight = h.weight(world, old);
                let a = p.control_mut(world);
                a.used_cargo = a.used_cargo.wrapping_sub(weight);
            }
            if now {
                let weight = h.weight(world, new);
                let a = p.control_mut(world);
                a.used_cargo = a.used_cargo.wrapping_add(weight);
            }
            (was, now)
        });
        if !old_aircraft {
            continue;
        }
        let mut s = 0;
        while SlotAt(p, s).apply().is_some() {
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

/// Process a lost airport up to the next kill or change of destination.
/// The list of alternatives was fixed before any callbacks.
struct Stranded<'a, H: ?Sized> {
    entry: QueueEntry,
    planes: &'a H,
    found: &'a [Candidate],
}
impl<H: PlaneRecords + ?Sized> PlayerMutation for Stranded<'_, H> {
    type Output = Option<(usize, Unit, Option<Unit>)>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let Self { entry: e, planes: h, found } = self;
        let slot = e.p.control(world).slots.get(e.s)?;
        let queue = if e.takeoff { &slot.takeoff } else { &slot.landing };
        for (i, item) in queue.iter().enumerate().skip(e.i) {
            let unit = item.unit_ptr();
            if e.takeoff {
                let z = h.location(world, unit).m[2][3];
                if z < h.cruise_altitude(world, unit) * 0.35f32
                    && !h.in_container(world, unit)
                    && h.hit_points(world, unit) > 0
                {
                    return Some((i, unit, None));
                }
            } else if h.hit_points(world, unit) > 0 {
                let needed = h.weight(world, unit);
                return Some((i, unit, first_with_room(found, needed)));
            }
        }
        None
    }
}

/// `SendPlanesAway` (0x54fa2b): for a lost airport, its departing planes still low outside it die; each landing one
/// goes to the nearest airport with room, or dies.
pub fn send_planes_away<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    let airport = p.airport(s);
    let found = candidates(p, h, airport);
    for takeoff in [true, false] {
        let mut i = 0;
        while let Some((idx, unit, target)) =
            (Stranded { entry: QueueEntry { p, s, takeoff, i }, planes: &*h, found: &found }).apply()
        {
            i = idx + 1;
            match target {
                Some(target) => h.reroute(unit, target),
                None => h.kill(unit),
            }
        }
    }
}

/// The lost airport's removal (`RemoveAirport`'s and `Update`'s): its dead planes dropped, its capacity taken off,
/// its planes sent away and released, the airport dereferenced and its slot erased.
fn drop_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) {
    let airport = p.airport(s);
    drop_dead_planes(p, h, s);
    UnitStep::live(airport as u64, |step| {
        let capacity = h.capacity(step.world, step.handle as Unit);
        let a = p.control_mut(step.world);
        a.max_cargo = a.max_cargo.wrapping_sub(capacity);
    });
    send_planes_away(p, h, s);
    remove_from_entry(p, h, s, std::ptr::null_mut());
    h.dereference(airport);
    QueueEdit::DropSlot(p, s).apply();
}

/// `RemoveAirport` (0x54fc4c): every slot of the airport dropped.
pub fn remove_airport<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit) {
    let mut s = 0;
    while let Some(current) = SlotAt(p, s).apply() {
        if current == airport {
            drop_airport(p, h, s);
        } else {
            s += 1;
        }
    }
}

/// `RemovePlane` (0x54fcc1): the plane out of the given airport's queues.
pub fn remove_plane<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, airport: Unit, unit: Unit) {
    if let Some(s) = p.find(airport, false) {
        remove_from_entry(p, h, s, unit);
    }
}

/// `RepairPointers` (0x54fcf4): the loaded ids back to units (each referenced), the planes and airports that no
/// longer exist dropped.
pub fn repair_pointers<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) -> i32 {
    let mut s = 0;
    while let Some(raw) = SlotAt(p, s).apply() {
        let airport = h.resolve(raw as usize as u32);
        if airport.is_null() {
            QueueEdit::DropSlot(p, s).apply();
            continue;
        }
        QueueEdit::RestoreAirport(p, s, airport).apply();
        h.reference(airport);
        for takeoff in [false, true] {
            let mut i = 0;
            while let Some(item) = p.item(s, takeoff, i) {
                let unit = h.resolve(item.unit_ptr() as usize as u32);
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
    UnitStep::live(unit as u64, |UnitStep { world, handle, .. }| {
        let a = p.control(world);
        let needed = h.weight(world, handle as Unit);
        if a.used_cargo > a.max_cargo {
            return None;
        }
        first_with_room(&a.candidates_in(world, h, handle as Unit), needed)
    })
    .unwrap_or_default()
}

struct AirportAlive<'a, H: ?Sized>(SlotAt, &'a H);
impl<H: PlaneRecords + ?Sized> PlayerMutation for AirportAlive<'_, H> {
    type Output = Option<bool>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let airport = self.0.apply_in(world)?;
        Some(self.1.hit_points(world, airport) > 0)
    }
}

/// `Update` (0x5501d4): each airport's landings, then its takeoffs; a destroyed airport dropped.
pub fn update<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H) {
    let mut s = 0;
    while let Some(alive) = AirportAlive(SlotAt(p, s), &*h).apply() {
        if alive {
            // UpdateLandings' flag: the original's always-false BlocksTakeoffs never sets it
            update_landings(p, h, s);
            update_takeoffs(p, h, s);
            s += 1;
        } else {
            drop_airport(p, h, s);
        }
    }
}

// Decide over one controller and its planes. Rerouting and releasing can reenter
// the same queue, so the next decision must reacquire the slot by index.
enum Landing {
    Remove(Unit),
    Continue,
    Divert(Unit, Option<Unit>),
}
struct NextLanding<'a, H: ?Sized>(AtcRef, usize, usize, &'a mut H);
impl<H: PlaneRecords + ?Sized> PlayerMutation for NextLanding<'_, H> {
    type Output = Option<Landing>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let Self(p, s, i, h) = self;
        let unit = p.control(world).slots.get(s)?.landing.get(i)?.unit_ptr();
        let weight = h.weight(world, unit);
        if !h.set_clearance(world.units_mut(), unit, true) || h.in_container(world, unit) {
            return Some(Landing::Remove(unit));
        }
        let a = p.control(world);
        let slot = &a.slots[s];
        if h.slot_room(world, slot) < weight.wrapping_neg() {
            let found = a.candidates_in(world, h, slot.airport_ptr());
            return Some(Landing::Divert(unit, first_with_room(&found, weight)));
        }
        Some(Landing::Continue)
    }
}

/// Grant clearance in order, stopping as soon as one landed or dead plane leaves.
pub fn update_landings<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) -> bool {
    let mut i = 0;
    while let Some(action) = NextLanding(p, s, i, h).apply() {
        match action {
            Landing::Remove(unit) => {
                h.dereference(unit);
                p.remove_item(s, false, i);
                return true;
            }
            Landing::Continue => {}
            Landing::Divert(unit, target) => match target {
                Some(target) if queue_request(p, h, target, unit, 1) == 0 => h.reroute(unit, target),
                _ => h.kill(unit),
            },
        }
        i += 1;
    }
    false
}
struct NextDeparture<'a, H: ?Sized>(AtcRef, usize, &'a mut H);
impl<H: PlaneRecords + ?Sized> PlayerMutation for NextDeparture<'_, H> {
    type Output = Option<(Unit, bool)>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let Self(p, s, h) = self;
        let unit = p.control(world).slots.get(s)?.takeoff.front()?.unit_ptr();
        let granted = h.set_clearance(world.units_mut(), unit, true);
        let done = !granted || takeoff_done(world, h, p.control(world).slots[s].airport_ptr(), unit);
        Some((unit, done))
    }
}

/// `UpdateTakeoffs` (0x550487): the departing planes cleared in queue order, each that left or died dropped; false
/// at the first still leaving.
pub fn update_takeoffs<H: AtcHost + ?Sized>(p: AtcRef, h: &mut H, s: usize) -> bool {
    let mut result = false;
    while let Some((unit, done)) = NextDeparture(p, s, h).apply() {
        result = done;
        if !result {
            break;
        }
        h.dereference(unit);
        p.revoke_and_remove(h, unit, s, true, 0);
    }
    result
}

use super::atc_views::Live;

/// Allocate all traffic types in index order. Nothing can reenter the player
/// until its technology setup has finished installing the new controls.
pub(super) fn initialize_player(world: &mut crate::World, player: u64) {
    let controls = std::array::from_fn(|_| Some(world.atcs_mut().insert(EeUnitsAtc::default())));
    if let Some(player) = world.player_by_handle_mut(player) {
        player.objects.mAirTraffic = controls;
    }
}

/// Keep the original controller's generation across airport callbacks.
/// Look up its owner together with the first slot. Only clear the player's
/// link once the last callback has finished releasing the controller.
struct RetireControl {
    player: u64,
    index: usize,
    controller: Option<AtcId>,
    slot: usize,
}

impl super::player::PlayerMutation for &mut RetireControl {
    type Output = Option<AtcId>;

    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let id = match self.controller {
            Some(id) => id,
            None => world.player_by_handle(self.player)?.objects.mAirTraffic[self.index]?,
        };
        if let Some(control) = world.atcs().get(id) {
            if self.slot < control.slots.len() {
                self.controller = Some(id);
                return Some(id);
            }
            world.atcs_mut().remove(id);
        }
        if let Some(player) = world.player_by_handle_mut(self.player) {
            player.objects.mAirTraffic[self.index] = None;
        }
        None
    }
}

pub(super) fn delete(player: u64, index: usize) {
    let mut state = RetireControl { player, index, controller: None, slot: 0 };
    while let Some(id) = state.apply() {
        release_slot(AtcRef(id), &mut Live, state.slot);
        state.slot += 1;
    }
}

// ---- internal methods over the live units

pub fn host_add_cargo_weight(p: AtcId, unit: Unit) {
    add_cargo_weight(AtcRef(p), &mut Live, unit);
}
pub fn host_remove_cargo_weight(p: AtcId, unit: Unit) {
    remove_cargo_weight(AtcRef(p), &mut Live, unit);
}
pub fn host_add_airport(p: AtcId, airport: Unit) {
    add_airport(AtcRef(p), &mut Live, airport);
}
pub fn host_queue_request(p: AtcId, airport: Unit, unit: Unit, kind: i32) -> i32 {
    queue_request(AtcRef(p), &mut Live, airport, unit, kind) as i32
}
pub fn host_free_cargo_weight(p: AtcId, airport: Unit) -> i32 {
    free_cargo_weight(AtcRef(p), &mut Live, airport) as i32
}
pub fn host_remove_from_takeoff_queues(p: AtcId, unit: Unit) -> bool {
    remove_from_takeoff_queues(AtcRef(p), &mut Live, unit)
}
pub fn host_clear_airport_queue(p: AtcId, airport: Unit, kind: i32) -> bool {
    clear_airport_queue(AtcRef(p), &mut Live, airport, kind)
}
pub fn host_queue_position(p: AtcId, unit: Unit, queue: AirportQueue) -> i32 {
    queue_position(AtcRef(p), &mut Live, unit, queue)
}
pub fn host_remove_plane(p: AtcId, airport: Unit, unit: Unit) {
    remove_plane(AtcRef(p), &mut Live, airport, unit);
}
pub fn host_repair_pointers(p: AtcId) -> i32 {
    repair_pointers(AtcRef(p), &mut Live) as i32
}
pub fn host_find_nearest_airport(p: AtcId, unit: Unit) -> Unit {
    find_nearest_airport(AtcRef(p), &mut Live, unit)
}
pub fn host_update(p: AtcId) {
    update(AtcRef(p), &mut Live);
}

// ---- external C ABI entry points

/// `RemoveAirport(airport)` (the airport is gone)
pub fn ee_units_atc_remove_airport(p: AtcId, airport: Unit) {
    remove_airport(AtcRef(p), &mut Live, airport);
}
/// Stream each line to the caller's out-of-sync log.
pub fn ee_units_atc_dump(p: AtcId, line: impl FnMut(String)) {
    dump(AtcRef(p), &mut Live, line);
}
/// `ReplaceUnits`: (old, new) pairs (the physics' `EEPUnitSwap`s)
pub fn ee_units_atc_replace(p: AtcId, swaps: &[(u64, u64)]) {
    replace_units(AtcRef(p), &mut Live, swaps);
}

impl EeUnitsAtc {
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
