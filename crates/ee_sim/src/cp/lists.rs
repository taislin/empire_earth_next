//! The computer player's lists as Rust's (the AI Thread cluster, round 2): the resource centres (`EECPResourceCenter`
//! whole: its members are [`CpCenter`], its members' bodies the forwarders below with their PLCE records), the
//! favourite types' history, the units to kill and the danger zones. `EEComputerPlayer`'s record owns them
//! ([`super::fields::EeCpFields::mLists`], made after `Init`).
//!
//! A centre is a box at a fixed address: its address is the handle the bodies (`resource_center`) and the C++ hand
//! round, as the `EECPResourceCenter*` was. The forwarders keep the C++ ones' PLCE scopes (TEST ONLY), through the
//! host's capture operations (`PlaceHost::scope_*`).

// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

use super::file::{SaveFile, OK};
use super::place_host::{PlaceHost, Tile};
use super::resource_center as rc;

/// `EEUnitHandle`'s none.
pub const EE_CP_LISTS_NONE: u32 = 0xffff_ffff;

// the PLCE methods of the centres (ee/EECPPlaceCapture.h)
pub const EE_CP_PLCE_CENTER_ADD_UNIT: u32 = 60;
pub const EE_CP_PLCE_CENTER_CONTAINS: u32 = 61;
pub const EE_CP_PLCE_CENTER_ADOPT_DROP_SITE: u32 = 62;
pub const EE_CP_PLCE_CENTER_LOAD: u32 = 68;
pub const EE_CP_PLCE_CENTER_RESTORE: u32 = 69;
pub const EE_CP_PLCE_CENTER_IS_WITHIN_RADIUS: u32 = 70;
pub const EE_CP_PLCE_CENTER_SAVE: u32 = 71;
pub const EE_CP_PLCE_CENTER_SET_UNIT: u32 = 72;
pub const EE_CP_PLCE_CENTER_SET_ACTIVE: u32 = 73;
pub const EE_CP_PLCE_CENTER_RELEASE_UNIT: u32 = 74;
pub const EE_CP_PLCE_CENTER_GET_CENTER: u32 = 75;

/// A resource centre (`EECPResourceCenter`): its resource units (handles, in order; referenced), its main unit (a
/// handle; referenced), whether it is active.
#[derive(Clone, Debug, PartialEq)]
pub struct CpCenter {
    pub units: Vec<u32>,
    pub main: u32,
    pub active: bool,
}

impl Default for CpCenter {
    fn default() -> Self {
        CpCenter { units: Vec::new(), main: EE_CP_LISTS_NONE, active: false }
    }
}

/// A danger zone: a tile and the game time it was noted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCpDangerZone {
    pub x: i32,
    pub y: i32,
    pub time: u32,
}

/// The computer player's lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeCpLists {
    /// `mResourceCenters`
    pub centers: Vec<Box<CpCenter>>,
    /// `mFavoriteTypeHistory`: (unit type, epoch)
    pub history: Vec<(u32, i32)>,
    /// `mUnitsToKill` (handles; referenced)
    pub kill: Vec<u32>,
    /// `mDangerZones`
    pub zones: Vec<EeCpDangerZone>,
}

/// Runs `f` on the live centre identified by handle `c` through the host's owned lists.
fn with_center<H: PlaceHost + ?Sized, R>(h: &mut H, c: u64, f: impl FnOnce(&mut CpCenter) -> R) -> R {
    let mut f = Some(f);
    let mut out = None;
    h.with_center_mut(c, &mut |cc| {
        if let Some(f) = f.take() {
            out = Some(f(cc));
        }
    });
    out.expect("live resource centre")
}

pub fn center_addr(c: &CpCenter) -> u64 {
    std::ptr::from_ref(c) as usize as u64
}

/// A new centre, not listed (`new EECPResourceCenter`); [`EeCpLists::list_center`] takes it.
pub fn new_center() -> Box<CpCenter> {
    Box::default()
}

impl EeCpLists {
    /// Lists a centre made by [`new_center`] at the end or the front.
    pub fn list_center(&mut self, c: Box<CpCenter>, front: bool) {
        if front {
            self.centers.insert(0, c);
        } else {
            self.centers.push(c);
        }
    }

    /// The centres' handles, in order.
    pub fn handles(&self) -> impl Iterator<Item = u64> + '_ {
        self.centers.iter().map(|c| center_addr(c))
    }

    /// Centre `i`'s handle.
    pub fn handle_at(&self, i: usize) -> u64 {
        center_addr(&self.centers[i])
    }

    /// Looks up the owned centre matching handle `c`.
    pub fn center_mut(&mut self, c: u64) -> Option<&mut CpCenter> {
        self.centers.iter_mut().find(|cc| center_addr(cc) == c).map(Box::as_mut)
    }
}

// ---- the forwarders (the C++ members' PLCE scopes: the scope's words only when it records)

struct Scope(u64);

fn open<H: PlaceHost + ?Sized>(h: &mut H, method: u32) -> Scope {
    Scope(h.scope_open(method))
}

fn word<H: PlaceHost + ?Sized>(h: &mut H, s: &Scope, w: i64) {
    h.scope_word(s.0, w as u32);
}

/// `State(center)`: its units' ids, its main unit's id (not the active flag).
fn state_ref<H: PlaceHost + ?Sized>(h: &mut H, s: &Scope, cc: &CpCenter) {
    if !h.scope_on(s.0) {
        return;
    }
    let (units, main) = (cc.units.clone(), cc.main);
    word(h, s, units.len() as i64);
    for id in units {
        word(h, s, i64::from(id));
    }
    word(h, s, i64::from(main));
}

fn state<H: PlaceHost + ?Sized>(h: &mut H, s: &Scope, c: u64) {
    if !h.scope_on(s.0) {
        return;
    }
    let (units, main) = with_center(h, c, |cc| (cc.units.clone(), cc.main));
    word(h, s, units.len() as i64);
    for id in units {
        word(h, s, i64::from(id));
    }
    word(h, s, i64::from(main));
}

fn close<H: PlaceHost + ?Sized>(h: &mut H, s: Scope) {
    h.scope_close(s.0);
}

/// `AddUnit`: the unit referenced and listed.
pub fn add_unit<H: PlaceHost + ?Sized>(h: &mut H, c: u64, unit: u64) {
    let s = open(h, EE_CP_PLCE_CENTER_ADD_UNIT);
    h.scope_unit(s.0, unit);
    h.unit_reference(unit);
    let handle = h.unit_handle(unit);
    with_center(h, c, |cc| cc.units.push(handle));
    state(h, &s, c);
    close(h, s);
}

/// `EECPResourceCenter(player, unit)`: a new centre (not listed) holding the unit if any.
pub fn create<H: PlaceHost + ?Sized>(h: &mut H, unit: u64) -> Box<CpCenter> {
    let mut c = new_center();
    if unit != 0 {
        let s = open(h, EE_CP_PLCE_CENTER_ADD_UNIT);
        h.scope_unit(s.0, unit);
        h.unit_reference(unit);
        let handle = h.unit_handle(unit);
        c.units.push(handle);
        state_ref(h, &s, &c);
        close(h, s);
    }
    c
}

/// `Contains`.
pub fn contains<H: PlaceHost + ?Sized>(h: &mut H, c: u64, unit: u64) -> bool {
    let s = open(h, EE_CP_PLCE_CENTER_CONTAINS);
    h.scope_unit(s.0, unit);
    let r = rc::contains(h, c, unit);
    word(h, &s, i64::from(r));
    close(h, s);
    r
}

/// `AdoptDropSite`: the drop site becomes the main building of a centre with none within the drop-off distance of
/// one of its units.
pub fn adopt_drop_site<H: PlaceHost + ?Sized>(h: &mut H, c: u64, unit: u64) {
    let s = open(h, EE_CP_PLCE_CENTER_ADOPT_DROP_SITE);
    h.scope_unit(s.0, unit);
    state(h, &s, c);
    if rc::adopt_drop_site(h, c, unit) {
        let handle = h.unit_handle(unit);
        with_center(h, c, |cc| cc.main = handle);
        h.unit_reference(unit);
    }
    state(h, &s, c);
    close(h, s);
}

/// `GetCenter` (`tile` in and out).
pub fn get_center<H: PlaceHost + ?Sized>(h: &mut H, c: u64, tile: &mut Tile) {
    let s = open(h, EE_CP_PLCE_CENTER_GET_CENTER);
    state(h, &s, c);
    let (has_units, main) = with_center(h, c, |cc| (!cc.units.is_empty(), cc.main));
    let set = has_units || h.resolve(main) != 0;
    rc::get_center(h, c, tile);
    word(h, &s, if set { i64::from(tile[0]) } else { 0 });
    word(h, &s, if set { i64::from(tile[1]) } else { 0 });
    close(h, s);
}

/// `IsWithinRadius`.
pub fn is_within_radius<H: PlaceHost + ?Sized>(h: &mut H, c: u64, unit: u64) -> bool {
    let s = open(h, EE_CP_PLCE_CENTER_IS_WITHIN_RADIUS);
    h.scope_unit(s.0, unit);
    state(h, &s, c);
    let r = rc::is_within_radius(h, c, unit);
    word(h, &s, i64::from(r));
    close(h, s);
    r
}

/// `SetUnit`: the main building (the reference moved from the old one).
pub fn set_unit<H: PlaceHost + ?Sized>(h: &mut H, c: u64, unit: u64) {
    let s = open(h, EE_CP_PLCE_CENTER_SET_UNIT);
    h.scope_unit(s.0, unit);
    let main = with_center(h, c, |cc| cc.main);
    let old = h.resolve(main);
    if old != 0 {
        h.unit_dereference(old);
    }
    let handle = if unit != 0 { h.unit_handle(unit) } else { EE_CP_LISTS_NONE };
    with_center(h, c, |cc| cc.main = handle);
    if unit != 0 {
        h.unit_reference(unit);
    }
    state(h, &s, c);
    close(h, s);
}

/// `ReleaseUnit`: the main building released when it is the unit.
pub fn release_unit<H: PlaceHost + ?Sized>(h: &mut H, c: u64, unit: u64) {
    let s = open(h, EE_CP_PLCE_CENTER_RELEASE_UNIT);
    h.scope_unit(s.0, unit);
    let main = with_center(h, c, |cc| cc.main);
    let p = h.resolve(main);
    if p == unit {
        h.unit_dereference(p);
        with_center(h, c, |cc| cc.main = EE_CP_LISTS_NONE);
    }
    state(h, &s, c);
    close(h, s);
}

/// `SetActive`: activating a centre also works its centre out (the result unused).
pub fn set_active<H: PlaceHost + ?Sized>(h: &mut H, c: u64, active: bool, arg: i32) {
    let s = open(h, EE_CP_PLCE_CENTER_SET_ACTIVE);
    word(h, &s, i64::from(active));
    word(h, &s, i64::from(arg));
    with_center(h, c, |cc| cc.active = active);
    if active {
        let mut t: Tile = [0, 0];
        rc::get_center(h, c, &mut t);
    }
    state(h, &s, c);
    close(h, s);
}

/// `Restore`.
pub fn restore<H: PlaceHost + ?Sized>(h: &mut H, c: u64, major: u32, minor: u32) -> i32 {
    let s = open(h, EE_CP_PLCE_CENTER_RESTORE);
    word(h, &s, i64::from(major));
    word(h, &s, i64::from(minor));
    state(h, &s, c);
    let r = rc::restore(h, c);
    word(h, &s, i64::from(r));
    state(h, &s, c);
    close(h, s);
    r
}

/// `Save`.
pub fn save<H: PlaceHost + ?Sized>(h: &mut H, c: u64, major: u32, minor: u32, f: &mut SaveFile) -> i32 {
    let s = open(h, EE_CP_PLCE_CENTER_SAVE);
    word(h, &s, i64::from(major));
    word(h, &s, i64::from(minor));
    state(h, &s, c);
    let r = rc::save(h, f, c);
    word(h, &s, i64::from(r));
    close(h, s);
    r
}

/// `Load` into a new centre: the read's result and the centre, which the caller lists loaded or not (as the C++
/// pushed it).
pub fn load<H: PlaceHost + ?Sized>(h: &mut H, major: u32, minor: u32, f: &mut SaveFile) -> (i32, Box<CpCenter>) {
    let mut c = Box::<CpCenter>::default();
    let s = open(h, EE_CP_PLCE_CENTER_LOAD);
    word(h, &s, i64::from(major));
    word(h, &s, i64::from(minor));
    let r = rc::load_into(f, minor, &mut c);
    word(h, &s, i64::from(r));
    state(h, &s, center_addr(&c));
    word(h, &s, if minor >= rc::CP_ACTIVE_FLAG_VERSION && r == OK { i64::from(c.active) } else { 2 });
    close(h, s);
    (r, c)
}

// ---- the player's loops over its centres (the handles taken first: the forwarders change the centres, never the
// list)

/// `AdoptDropSite` by every centre (`UnitCompleted`, `UnitsSwapped`).
pub fn adopt_by_all<H: PlaceHost + ?Sized>(h: &mut H, centers: &[u64], unit: u64) {
    for &c in centers {
        adopt_drop_site(h, c, unit);
    }
}

/// `ReleaseUnit` by every centre (`UnitTaken`).
pub fn release_by_all<H: PlaceHost + ?Sized>(h: &mut H, centers: &[u64], unit: u64) {
    for &c in centers {
        release_unit(h, c, unit);
    }
}

/// `Restore` of every centre until one fails (`RestoreManagers`).
pub fn restore_all<H: PlaceHost + ?Sized>(h: &mut H, centers: &[u64], major: u32, minor: u32) -> i32 {
    let mut r = OK;
    for &c in centers {
        if r != OK {
            break;
        }
        r = restore(h, c, major, minor);
    }
    r
}

/// `DeleteVectorContents(mResourceCenters)` on the centres taken from the lists: every centre's units dereferenced
/// (not its main unit, as the destructor did), in order.
pub fn delete_centers<H: PlaceHost + ?Sized>(h: &mut H, centers: Vec<Box<CpCenter>>) {
    for c in centers {
        for &id in &c.units {
            let u = h.resolve(id);
            h.unit_dereference(u);
        }
    }
}

// ---- TEST ONLY (PLCE, CPEV): the digests of the lists

fn fnv(h: &mut u64, v: i64) {
    for b in (v as u32).to_le_bytes() {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
}

const FNV_BASIS: u64 = 0xcbf29ce484222325;

/// `Centers(player)`: the centres' count and an FNV-1a 64 of their units' ids and main units' ids (low, high).
pub fn centers_digest(l: &EeCpLists) -> [u32; 3] {
    let mut h = FNV_BASIS;
    for c in &l.centers {
        fnv(&mut h, c.units.len() as i64);
        for &id in &c.units {
            fnv(&mut h, i64::from(id));
        }
        fnv(&mut h, i64::from(c.main));
    }
    [l.centers.len() as u32, h as u32, (h >> 32) as u32]
}

/// `Player(player)`'s lists part: the history's count and FNV-1a (low), the units to kill's and the danger zones'
/// counts, the centres' count and FNV-1a (low) of their units, main units and active flags.
pub fn lists_digest(l: &EeCpLists) -> [u32; 6] {
    let mut h = FNV_BASIS;
    for &(first, second) in &l.history {
        fnv(&mut h, first as i64);
        fnv(&mut h, second as i64);
    }
    let history = h as u32;
    let mut h = FNV_BASIS;
    for c in &l.centers {
        fnv(&mut h, c.units.len() as i64);
        for &id in &c.units {
            fnv(&mut h, i64::from(id));
        }
        fnv(&mut h, i64::from(c.main));
        fnv(&mut h, i64::from(c.active));
    }
    [l.history.len() as u32, history, l.kill.len() as u32, l.zones.len() as u32, l.centers.len() as u32, h as u32]
}

/// A favourite types' history entry: (unit type, epoch).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCpHistoryEntry {
    pub unit_type: u32,
    pub epoch: i32,
}
