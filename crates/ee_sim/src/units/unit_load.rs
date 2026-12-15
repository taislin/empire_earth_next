//! Stream a unit into its arena records, preserving the original error labels.
//! Resolve each record anew between file operations. Saved IDs remain in
//! pending_load_refs until pointer repair runs after the load.
//!
//! Kept quirks: the original's locals carried from one read to the next (`theValue`, `theFraction`, `theFlag`,
//! `theState`), the fractions copied into the `long`s whatever their read returned (`FinishLoad` turns them back),
//! the results it ignored (the first collision tile word, the times updated, the holder's id) or overwrote (the build
//! queue's, the citizen queue's and the cargo's sections; a held unit read failing on the last one), its four error
//! labels (`LoadFlags`, `LoadLegacy`, `LoadLateVersions`, `LoadFinalVersions`) and its version tests. A bool crosses
//! the callback as 0 or 1 (a hand-edited byte other than 0 or 1 becomes true, as in player_save.rs).

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)]

use crate::units::dop_load::Restore;
use crate::units::dop_records::{RecordUpdate, UnitEdit};
use crate::units::save_prim::SaveIo;
use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
use crate::units::unit_save::EeUnitsUnitSaveIn;
use crate::world::Unit;

/// Safe scoped access to a unit record field block so no `&mut` borrow is held across host callbacks.
pub trait RecordAccess<T> {
    fn get_with<R>(&mut self, f: impl FnOnce(&T) -> R) -> R;
    fn set_with(&mut self, f: impl FnOnce(&mut T));
}

impl RecordAccess<EeUnitsRtsUnitFields> for EeUnitsRtsUnitFields {
    fn get_with<R>(&mut self, f: impl FnOnce(&EeUnitsRtsUnitFields) -> R) -> R {
        f(self)
    }
    fn set_with(&mut self, f: impl FnOnce(&mut EeUnitsRtsUnitFields)) {
        f(self)
    }
}

impl RecordAccess<EeUnitsUnitFields> for EeUnitsUnitFields {
    fn get_with<R>(&mut self, f: impl FnOnce(&EeUnitsUnitFields) -> R) -> R {
        f(self)
    }
    fn set_with(&mut self, f: impl FnOnce(&mut EeUnitsUnitFields)) {
        f(self)
    }
}

impl RecordAccess<EeUnitsComplexUnitFields> for EeUnitsComplexUnitFields {
    fn get_with<R>(&mut self, f: impl FnOnce(&EeUnitsComplexUnitFields) -> R) -> R {
        f(self)
    }
    fn set_with(&mut self, f: impl FnOnce(&mut EeUnitsComplexUnitFields)) {
        f(self)
    }
}

impl<T, A: RecordAccess<T> + ?Sized> RecordAccess<T> for &mut A {
    fn get_with<R>(&mut self, f: impl FnOnce(&T) -> R) -> R {
        (**self).get_with(f)
    }
    fn set_with(&mut self, f: impl FnOnce(&mut T)) {
        (**self).set_with(f)
    }
}

/// Project a single block while the arena is borrowed. File IO and callbacks
/// run between accesses and can replace the backing record.
trait UnitBlock {
    fn get(unit: &crate::world::Unit) -> &Self;
    fn get_mut(unit: &mut crate::world::Unit) -> &mut Self;
}

impl UnitBlock for EeUnitsRtsUnitFields {
    fn get(unit: &crate::world::Unit) -> &Self {
        &unit.rts
    }
    fn get_mut(unit: &mut crate::world::Unit) -> &mut Self {
        &mut unit.rts
    }
}

impl UnitBlock for EeUnitsUnitFields {
    fn get(unit: &crate::world::Unit) -> &Self {
        &unit.unit
    }
    fn get_mut(unit: &mut crate::world::Unit) -> &mut Self {
        &mut unit.unit
    }
}

impl UnitBlock for EeUnitsComplexUnitFields {
    fn get(unit: &crate::world::Unit) -> &Self {
        &unit.complex
    }
    fn get_mut(unit: &mut crate::world::Unit) -> &mut Self {
        &mut unit.complex
    }
}

struct ArenaUnit<'a, O> {
    records: &'a mut O,
    handle: u64,
}

impl<T: UnitBlock, O: super::eu_more::UnitRecords> RecordAccess<T> for ArenaUnit<'_, O> {
    fn get_with<R>(&mut self, f: impl FnOnce(&T) -> R) -> R {
        self.records.records(|world| {
            let unit = super::rec::unit_in(world, self.handle).expect("live unit");
            f(T::get(unit))
        })
    }
    fn set_with(&mut self, f: impl FnOnce(&mut T)) {
        self.records.records(|world| {
            let unit = super::rec::unit_mut_in(world, self.handle).expect("live unit");
            f(T::get_mut(unit));
        });
    }
}

/// A pending link to be resolved after all units are available.
#[derive(Clone, Copy)]
pub(super) enum Link {
    PatrolGroup,
    PreviousPart,
    NextPart,
    HomeBase,
    Container,
    GatheredResource,
    LastAttacker,
    Owner,
    Mine,
    Holder,
    Behavior,
    LastResource,
}
impl Link {
    pub(super) fn save_id(self, u: &mut Unit, id: u32) {
        match self {
            Self::PatrolGroup => {
                u.complex.mPatrolGroup = None;
                u.pending_load_refs_mut().patrol_group = id;
            }
            Self::PreviousPart => {
                u.complex.mPreviousPart = None;
                u.pending_load_refs_mut().previous_part = id;
            }
            Self::NextPart => {
                u.complex.mNextPart = None;
                u.pending_load_refs_mut().next_part = id;
            }
            Self::HomeBase => {
                u.complex.mHomeBase = None;
                u.pending_load_refs_mut().home_base = id;
            }
            Self::Container => {
                u.complex.mContainer = None;
                u.pending_load_refs_mut().container = id;
            }
            Self::GatheredResource => {
                u.complex.mGatheredResource = None;
                u.pending_load_refs_mut().gathered_resource = id;
            }
            Self::LastAttacker => {
                u.complex.mLastAttacker = None;
                u.pending_load_refs_mut().last_attacker = id;
            }
            Self::Owner => {
                u.complex.mOwner = None;
                u.pending_load_refs_mut().owner = id;
            }
            Self::Mine => {
                u.complex.mMine = None;
                u.pending_load_refs_mut().mine = id;
            }
            Self::Holder => {
                u.complex.mHolder = None;
                u.pending_load_refs_mut().holder = id;
            }
            Self::Behavior => {
                u.complex.mBehavior = None;
                u.pending_load_refs_mut().behavior = id;
            }
            Self::LastResource => {
                u.complex.mLastResource = None;
                u.pending_load_refs_mut().last_resource = id;
            }
        }
    }
}

/// Detach the owned queue before any goal destructor or file callback.
/// An in-range borrowed slot uses an empty stand-in for this section. An
/// out-of-range index uses the load's shared spare queue instead.
pub(super) struct TakeSavedQueue(pub usize);
impl RecordUpdate for TakeSavedQueue {
    type Output = Option<crate::units::goals::EeUnitsGoalQueue>;
    fn apply(self, world: &mut crate::World, unit: u64) -> Self::Output {
        let u = crate::units::rec::unit_mut_in(world, unit)?;
        if self.0 >= u.goal_queues().len() {
            return None;
        }
        let empty = crate::units::goals::EeUnitsGoalQueue { unit, ..Default::default() };
        Some(match u.owned_goal_queue_mut(self.0) {
            Some(slot) => std::mem::replace(slot, empty),
            None => empty,
        })
    }
}

pub(super) trait Loader: Restore {
    fn link(&mut self, link: Link, id: u32) {
        self.edit(UnitEdit::SavedLink(link, id));
    }
    fn launcher_class(&mut self, index: u32);
    fn scale(&mut self, saved: f32);
    fn start_action(&mut self, action: u32);
    fn release_attacker(&mut self);
    fn release_owner(&mut self);
    fn allocate_turrets(&mut self, count: u32);
    fn turret(&mut self, index: usize) -> i32;
    fn waypoints(&mut self) -> i32;
    fn goal_queues(&mut self) -> i32;
    fn projectile_start(&mut self) -> i32;
    fn location(&mut self) -> i32;
    fn angular_velocity(&mut self) -> i32;
    fn orientation(&mut self) -> i32;
    fn pair(&mut self) -> i32;
    fn color(&mut self) -> i32;
    fn fire_effect(&mut self) -> i32;
    fn path(&mut self) -> i32;
    fn last_map_position(&mut self) -> i32;
    fn contact_x(&mut self) -> i32;
    fn contact_y(&mut self) -> i32;
    fn contact_z(&mut self) -> i32;
}
/// `kUnsetHeading` (0x446db0): `mInitialContactHeading` before its read.
pub const EE_UNITS_UNSET_HEADING: f32 = -10000.0;

/// The reader: the host, the primitives, and the original's locals carried between reads.
struct R<'a, H: SaveIo> {
    host: &'a mut H,
    /// `theValue` (an `unsigned long`)
    value: i64,
    /// `theFraction`
    fraction: f32,
    /// `theFlag`
    flag: u8,
    /// `theState` (a `long`)
    state: i64,
    /// the file's minor version (the build queue's entries)
    minor: u32,
    /// the file carries the running state (the live state's counters and contacts)
    running: bool,
}

impl<H: SaveIo> R<'_, H> {
    fn long(&mut self, old: i64) -> (i32, i64) {
        let mut v = old as i32;
        (self.host.read_long(&mut v), i64::from(v))
    }
    fn ulong(&mut self, old: i64) -> (i32, i64) {
        let mut v = old as u32;
        (self.host.read_ulong(&mut v), i64::from(v))
    }
    fn ushort(&mut self, old: i64) -> (i32, i64) {
        let mut v = old as u16;
        (self.host.read_ushort(&mut v), i64::from(v))
    }
    fn read_f(&mut self, mut v: f32) -> (i32, f32) {
        (self.host.read_float(&mut v), v)
    }
    fn read_b(&mut self, old: u8) -> (i32, u8) {
        let mut v = old != 0;
        (self.host.read_bool(&mut v), u8::from(v))
    }
    /// `inFile.Read(theValue)`
    fn value(&mut self) -> i32 {
        let (r, v) = self.ulong(self.value);
        self.value = v;
        r
    }
    /// `inFile.Read(theFraction)`
    fn fraction(&mut self) -> i32 {
        let (r, v) = self.read_f(self.fraction);
        self.fraction = v;
        r
    }
}

/// Reads an integer member (`long`, `unsigned long`, `unsigned short`) through scoped record access.
macro_rules! rd_int {
    ($r:expr, $p:expr, $f:ident, $op:ident) => {{
        let old = $p.get_with(|rec| rec.$f) as i64;
        let (res, v) = $r.$op(old);
        $p.set_with(|rec| rec.$f = v as _);
        res
    }};
}
macro_rules! rd_long {
    ($r:expr, $p:expr, $f:ident) => {
        rd_int!($r, $p, $f, long)
    };
}
macro_rules! rd_ulong {
    ($r:expr, $p:expr, $f:ident) => {
        rd_int!($r, $p, $f, ulong)
    };
}
macro_rules! rd_ushort {
    ($r:expr, $p:expr, $f:ident) => {
        rd_int!($r, $p, $f, ushort)
    };
}
macro_rules! rd_float {
    ($r:expr, $p:expr, $f:ident) => {{
        let old = $p.get_with(|rec| rec.$f);
        let (res, v) = $r.read_f(old);
        $p.set_with(|rec| rec.$f = v);
        res
    }};
}
macro_rules! rd_bool {
    ($r:expr, $p:expr, $f:ident) => {{
        let old = u8::from($p.get_with(|rec| rec.$f));
        let (res, v) = $r.read_b(old);
        $p.set_with(|rec| rec.$f = v != 0);
        res
    }};
}
/// Stores a value into a member (no read).
macro_rules! put {
    ($p:expr, $f:ident, $v:expr) => {
        $p.set_with(|rec| rec.$f = $v)
    };
}
/// The original's `memcpy(&this->m, &theFraction, 4)`: the float's bits into the `long`'s low 32 bits.
macro_rules! put_bits {
    ($p:expr, $f:ident, $v:expr) => {
        $p.set_with(|rec| rec.$f = ($v as f32).to_bits() as i32)
    };
}

/// Runs the reads in order while each returns 0; the first non-zero result (0 when all read).
macro_rules! chain {
    ($($e:expr),+ $(,)?) => {{
        let mut r = 0;
        $( if r == 0 { r = $e; } )+
        r
    }};
}

/// `RTSUnit::Load`: the tile, the id, the flags (the editor selection cleared). The first read error.
pub fn rts_load<H: SaveIo, A: RecordAccess<EeUnitsRtsUnitFields>>(host: &mut H, mut rts: A) -> i32 {
    let mut rd = R { host, value: 0, fraction: 0.0, flag: 0, state: 0, minor: 0, running: false };
    let r = rd_long!(rd, rts, mTileX);
    if r != 0 {
        return r;
    }
    let r = rd_long!(rd, rts, mTileY);
    if r != 0 {
        return r;
    }
    let r = rd_ulong!(rd, rts, mUnitID);
    if r != 0 {
        return r;
    }
    let r = rd_bool!(rd, rts, mIsQueuedForDelete);
    if r != 0 {
        return r;
    }
    let mut r = rd_bool!(rd, rts, mIsEditorSelected);
    put!(rts, mIsEditorSelected, false);
    if r == 0 {
        r = rd_bool!(rd, rts, mIsValid);
    }
    r
}

/// `EEUnit::Load`: the base unit, the resource type, the hit points' saved fraction (its bits held in `mHitPoints`
/// until `FinishLoad`), the amount and an unused word. The first read error.
#[cfg(test)]
pub fn unit_load<H: SaveIo, A: RecordAccess<EeUnitsRtsUnitFields>, U: RecordAccess<EeUnitsUnitFields>>(
    host: &mut H,
    rts: A,
    unit: U,
) -> i32 {
    let base = rts_load(host, rts);
    unit_load_rest(host, unit, base)
}

fn unit_load_rest<H: SaveIo, U: RecordAccess<EeUnitsUnitFields>>(host: &mut H, mut unit: U, mut r: i32) -> i32 {
    if r == 0 {
        let mut rd = R { host, value: 0, fraction: 0.0, flag: 0, state: 0, minor: 0, running: false };
        r = rd_ulong!(rd, unit, mResourceType);
        if r == 0 {
            r = rd.fraction();
            put_bits!(unit, mHitPoints, rd.fraction);
            if r == 0 {
                r = rd_long!(rd, unit, mResourceAmount);
                if r == 0 {
                    // theUnused
                    r = rd.long(0).0;
                }
            }
        }
    }
    r
}

/// `EEComplexUnit::Load` after `EEUnit::Load` (its result `base`): the sections, the members, the version-dependent
/// tail and the port's live state, in the original's order with its labels. The read status.
pub(super) fn complex_load_rest<H: Loader, C: RecordAccess<EeUnitsComplexUnitFields>>(
    host: &mut H,
    mut cx: C,
    inp: &EeUnitsUnitSaveIn,
    base: i32,
) -> i32 {
    let mut rd =
        R { host, value: 0, fraction: 0.0, flag: 0, state: 0, minor: inp.minor, running: inp.running_state != 0 };
    let (major, minor) = (inp.major, inp.minor);
    let mut r = base;
    if r == 0 {
        // (a failed read goes on at LoadFlags, whose first read starts a new result)
        load_to_flags(&mut rd, &mut cx);
        // LoadFlags:
        r = chain!(
            rd_ulong!(rd, cx, mConversionStartTime),
            rd_ushort!(rd, cx, mCollisionState),
            rd_bool!(rd, cx, mIsDisabled),
            rd_bool!(rd, cx, mIsDeletable),
            rd_bool!(rd, cx, mIsCommandable),
            rd_bool!(rd, cx, mIsAnimationPaused),
            rd_bool!(rd, cx, mHasArrived),
            rd_bool!(rd, cx, mIsPathDone),
            rd_bool!(rd, cx, mIsClearanceGranted),
        );
        if r == 0 {
            r = rd_bool!(rd, cx, mIsBuilt);
        }
        // LoadLegacy:
        if minor <= 0x1b {
            for _ in 0..2 {
                if r == 0 {
                    let (res, v) = rd.read_b(rd.flag);
                    rd.flag = v;
                    r = res;
                }
            }
        } else {
            if r == 0 {
                r = rd_float!(rd, cx, mOpacity);
            }
            if r == 0 {
                r = rd_bool!(rd, cx, mIsCloaked);
            }
        }
        if r == 0 {
            r = rd.value();
            rd.host.link(Link::GatheredResource, rd.value as u32);
            if r == 0 {
                r = rd_ulong!(rd, cx, mNumAreaEffects);
                if r == 0 {
                    r = rd_ulong!(rd, cx, mU2FC);
                }
            }
        }
        rd.host.release_attacker();
        if r == 0 {
            r = rd.value();
            rd.host.link(Link::LastAttacker, rd.value as u32);
        }
        rd.host.release_owner();
        if r == 0 {
            r = rd.value();
            rd.host.link(Link::Owner, rd.value as u32);
            if r == 0 {
                r = rd.fraction();
                put_bits!(cx, mGarrisonCount, rd.fraction);
                if r == 0 {
                    r = chain!(
                        rd_long!(rd, cx, mGarrisonPopulation),
                        rd_bool!(rd, cx, mIsPaidFor),
                        rd_long!(rd, cx, mNumBuilders)
                    );
                }
            }
        }
        rd.value = 0xffff_ffff;
        rd.host.link(Link::Mine, u32::MAX);
        if r == 0 {
            r = rd.value();
            rd.host.link(Link::Mine, rd.value as u32);
            if r == 0 {
                r = chain!(
                    rd.host.pair(),
                    rd_bool!(rd, cx, mIsDetachedFromAI),
                    rd.host.color(),
                    rd_bool!(rd, cx, mIsTinted),
                    rd_bool!(rd, cx, mIsLocked),
                    rd_ulong!(rd, cx, mGateDirection),
                    rd_float!(rd, cx, mOpenFraction),
                );
                if r == 0 {
                    r = rd.host.goal_queues();
                }
            }
        }
        rd.value = 0;
        if r == 0 {
            r = rd.value();
            rd.host.edit(UnitEdit::Herd(crate::ids::HerdHandle::from_raw(rd.value as u32 as usize)));
        }
        rd.value = 0xffff_ffff;
        if r == 0 {
            // (its result not kept)
            rd.value();
            rd.host.link(Link::Holder, rd.value as u32);
        }
        let (res, jumped) = crate::units::dop_load::held_units(rd.host, &mut rd.value);
        r = res;
        if !jumped {
            r = load_to_late(&mut rd, &mut cx);
        }
        // LoadLateVersions:
        if minor >= 0xc9 && r == 0 {
            r = rd_bool!(rd, cx, mIsFoundation);
            if r == 0 && (major != 0 || minor >= 0xcd) {
                // (its loop reads into the original's `theState`)
                r = crate::units::dop_load::unit_variables(rd.host, &mut rd.state);
            }
        }
        if minor >= 0xd3 && r == 0 {
            r = rd_long!(rd, cx, mFormationRank);
            if r == 0 {
                r = rd_long!(rd, cx, mWaterState);
            }
        }
        if minor >= 0xd5 && r == 0 {
            r = rd.host.last_map_position();
        }
        if minor >= 0xe2 && r == 0 {
            r = rd_ulong!(rd, cx, mCloaked);
        }
        if minor >= 0xe8 && r == 0 {
            r = rd_ulong!(rd, cx, mCamouflageTimer);
        }
    }
    // LoadFinalVersions:
    if major == 0 && minor <= 0xea {
        put!(cx, mIsSpecialAttack, false);
        put!(cx, mDisabledReason, 0);
    } else if r == 0 {
        r = rd_bool!(rd, cx, mIsSpecialAttack);
        if r == 0 {
            r = rd_ulong!(rd, cx, mDisabledReason);
        }
    }
    if minor < 0xf3 {
        put!(cx, mPlanetID, 0);
    } else if r == 0 {
        r = rd_ushort!(rd, cx, mPlanetID);
    }
    if major == 0 && minor < 0xf4 {
        put!(cx, mSight, 0.0);
    } else if r == 0 {
        r = rd_float!(rd, cx, mSight);
    }
    if (major != 0 || minor >= 0xf5) && r == 0 {
        r = rd_ulong!(rd, cx, mU32C);
    }
    if r == 0 && inp.live_state != 0 {
        r = crate::units::dop_load::live_state(rd.host, rd.running);
    }
    r
}

/// From the build queue to the times updated: the part a failed read leaves for `LoadFlags` (whose first read
/// starts a new result).
fn load_to_flags<H: Loader, C: RecordAccess<EeUnitsComplexUnitFields>>(rd: &mut R<'_, H>, cx: &mut C) -> i32 {
    put!(cx, mInitialContactHeading, EE_UNITS_UNSET_HEADING);
    rd.host.edit(UnitEdit::Behavior(crate::world::unit_fields::behavior_id_from_index(5)));
    // each section's count read starts a new result: the build queue's, the citizen queue's and the cargo's errors
    // are not tested
    use crate::units::dop_load as dl;
    dl::build_queue(rd.host, rd.minor);
    dl::ids(rd.host, UnitEdit::ClearCitizens, UnitEdit::PushCitizen, &mut rd.value);
    dl::ids(rd.host, UnitEdit::ClearCargo, UnitEdit::PushCargo, &mut rd.value);
    let mut r = rd.host.waypoints();
    if r != 0 {
        return r;
    }
    r = chain!(rd.host.projectile_start(), rd.host.location());
    if r != 0 {
        return r;
    }
    let (res, flag) = rd.read_b(rd.flag);
    rd.flag = flag;
    put!(cx, mIsFiringHigh, flag != 0);
    if res != 0 {
        return res;
    }
    // theScale
    let (res, scale) = rd.read_f(0.0);
    if res != 0 {
        return res;
    }
    rd.host.scale(scale);
    r = rd.value();
    rd.host.edit(UnitEdit::Frame(rd.value as u32));
    r = chain!(r, rd.host.angular_velocity(), rd.host.orientation());
    if r != 0 {
        return r;
    }
    // the first word's result is not tested
    let (_, x) = rd.long(rd.state);
    rd.state = x;
    rd.host.edit(UnitEdit::CollisionX(rd.state as i32));
    let (res, y) = rd.long(rd.state);
    rd.state = y;
    rd.host.edit(UnitEdit::CollisionY(rd.state as i32));
    r = chain!(res, rd.value());
    if r != 0 {
        return r;
    }
    rd.host.launcher_class(rd.value as u32);
    for link in [Link::PatrolGroup, Link::PreviousPart, Link::NextPart, Link::HomeBase, Link::Container] {
        r = rd.value();
        rd.host.link(link, rd.value as u32);
        if r != 0 {
            return r;
        }
    }
    // theAction (its own local: no old value carried)
    let (res, action) = rd.ulong(0);
    rd.host.start_action(action as u32);
    if res != 0 {
        return res;
    }
    // thePartsResult and theCount
    let (mut parts, count) = rd.long(0);
    if parts != 0 {
        return parts;
    }
    rd.host.allocate_turrets(count as u32);
    put!(cx, mNumTurretAngles, count as _);
    let mut q = 0i64;
    while q < count {
        if parts != 0 {
            return parts;
        }
        parts = rd.host.turret(q as usize);
        q += 1;
    }
    if parts != 0 {
        return parts;
    }
    r = chain!(
        rd_float!(rd, cx, mHeight),
        rd_float!(rd, cx, mVelocity),
        rd_float!(rd, cx, mF220),
        rd_float!(rd, cx, mF21C),
        rd_long!(rd, cx, mCurrentResearch),
        rd_ulong!(rd, cx, mAnimation),
        rd_ulong!(rd, cx, mCurrentPhysicsAction),
        rd_ulong!(rd, cx, mCurrentPhysicsOrder),
        rd_ulong!(rd, cx, mFacing),
        rd_float!(rd, cx, mLaunchYaw),
    );
    if r != 0 {
        return r;
    }
    r = rd.fraction();
    put_bits!(cx, mLastHitPoints, rd.fraction);
    if r != 0 {
        return r;
    }
    r = chain!(rd_long!(rd, cx, mExitingUnitID), rd_long!(rd, cx, mCrewHitPoints), rd_long!(rd, cx, mProductionTime));
    if r != 0 {
        return r;
    }
    r = rd.fraction();
    put_bits!(cx, mFlightTime, rd.fraction);
    if r != 0 {
        return r;
    }
    r = chain!(
        rd_long!(rd, cx, mReloadTimer),
        rd_long!(rd, cx, mCargoRoom),
        rd_long!(rd, cx, mRottingAwayTime),
        rd_long!(rd, cx, mTargetSearchTimer),
        rd_long!(rd, cx, mWorkTimer),
        rd_long!(rd, cx, mRegenerationTimer),
        rd_float!(rd, cx, mHealSearchTimer),
        rd_float!(rd, cx, mCollisionResolutionCount),
        rd_long!(rd, cx, mWakeTimer),
        rd_long!(rd, cx, mTrailEffectTimer),
        rd_ulong!(rd, cx, mAmmunition),
        rd_ulong!(rd, cx, mAnimationTime),
        rd.value(),
        rd_ulong!(rd, cx, mWeaponTagPoint),
    );
    if r != 0 {
        return r;
    }
    // (its result not kept)
    rd_ulong!(rd, cx, mTimesUpdated);
    0
}

/// From the growth to the last resource: the part after the held units (a failed read goes on at
/// `LoadLateVersions`). The result.
fn load_to_late<H: Loader, C: RecordAccess<EeUnitsComplexUnitFields>>(rd: &mut R<'_, H>, cx: &mut C) -> i32 {
    let mut r = chain!(
        rd_float!(rd, cx, mGrowth),
        rd_bool!(rd, cx, mB34F),
        rd_bool!(rd, cx, mIsRegrowing),
        rd_ulong!(rd, cx, mNumAttackers),
        rd_ulong!(rd, cx, mGrowTime),
        rd_ulong!(rd, cx, mGrazeTime),
        rd.host.fire_effect(),
    );
    if r != 0 {
        return r;
    }
    // the path's result is overwritten by the morale's first read
    rd.host.path();
    r = chain!(rd_long!(rd, cx, mPositiveMorale), rd_long!(rd, cx, mNegativeMorale));
    if r != 0 {
        return r;
    }
    r = rd.fraction();
    put_bits!(cx, mPower, rd.fraction);
    if r != 0 {
        return r;
    }
    r = chain!(
        rd_long!(rd, cx, mPowerRegenTimer),
        rd_bool!(rd, cx, mIsCloakable),
        rd.host.contact_x(),
        rd.host.contact_y(),
        rd.host.contact_z(),
        rd_float!(rd, cx, mInitialContactHeading),
    );
    if r != 0 {
        return r;
    }
    r = rd.value();
    rd.host.link(Link::Behavior, rd.value as u32);
    if r == 0 {
        r = rd_ushort!(rd, cx, mExperience);
        if r == 0 {
            r = rd.value();
            rd.host.link(Link::LastResource, rd.value as u32);
        }
    }
    r
}

/// Load the depth's record types against the live unit.
pub(super) fn load_with<H: Loader>(
    host: &mut H,
    records: &mut impl super::eu_more::UnitRecords,
    handle: u64,
    depth: i32,
    inp: &EeUnitsUnitSaveIn,
) -> i32 {
    let mut unit = ArenaUnit { records, handle };
    let base = rts_load(host, &mut unit);
    if depth < 1 {
        return base;
    }
    let r = unit_load_rest(host, &mut unit, base);
    if depth < 2 {
        return r;
    }
    complex_load_rest(host, unit, inp, r)
}

/// The maxima `EEComplexUnit::FinishLoad` turns the saved fractions back into amounts with (the unit's stats' and
/// class's).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsFinishLoadIn {
    /// `mStats->mMaxHitPoints` (the last hit points' fraction)
    pub max_hit_points: i32,
    /// `mStats->mFlightTime`
    pub flight_time: i32,
    /// `GetUnitClass()->mGarrisonCapacity`
    pub garrison_capacity: i32,
    /// `mStats->mPower`
    pub power: i32,
}

/// The float a load left in a `long`'s first four bytes (`memcpy(&theFraction, &this->m, 4)`; little-endian).
fn bits_of(value: i32) -> f32 {
    f32::from_bits(value as u32)
}

/// One fraction back into an amount: `(long)(fraction * maximum + 0.00001f)`, at least 1 when the fraction is not 0.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn amount(fraction: f32, product: f32) -> i32 {
    let v = (product + 0.00001) as i32;
    if fraction != 0.0 && v == 0 {
        1
    } else {
        v
    }
}

/// `EEComplexUnit::FinishLoad`'s four fractions (0x5f3395), in its order and with its operand order.
pub fn finish_fractions(cx: &mut EeUnitsComplexUnitFields, input: &EeUnitsFinishLoadIn) {
    let f = bits_of(cx.mLastHitPoints);
    cx.mLastHitPoints = amount(f, input.max_hit_points as f32 * f);
    let f = bits_of(cx.mFlightTime);
    cx.mFlightTime = amount(f, f * input.flight_time as f32);
    let f = bits_of(cx.mGarrisonCount);
    cx.mGarrisonCount = amount(f, f * input.garrison_capacity as f32);
    let f = bits_of(cx.mPower);
    cx.mPower = amount(f, f * input.power as f32);
}

impl super::step::UnitStep<'_> {
    /// Finish the base unit after complex load callbacks. The saved fraction
    /// is untouched until both class and per-player stats can be resolved.
    pub(super) fn finish_load(self) {
        let Some(id) = self.key else { return };
        let Some(unit) = self.world.units().get(id) else { return };
        if unit.unit.mUnitClass.and_then(|class| self.world.class(class)).is_none() {
            return;
        }
        let Some(stats) = self.world.upgrade(crate::ids::StatsHandle::opt_u64(unit.unit.mStats)) else { return };
        let max_hp = stats.fields.mMaxHitPoints;
        let unit = self.world.units_mut().get_mut(id).expect("resolved unit");
        finish_hit_points(&mut unit.unit, max_hp);
    }
}

/// `EEUnit::FinishLoad`'s hit points (0x629973): rounded by `UMFloatToLong` (the UCRT's `lrintf`), unlike the four.
pub fn finish_hit_points(unit: &mut EeUnitsUnitFields, max_hit_points: i32) {
    let f = bits_of(unit.mHitPoints);
    let v = ee_base::math::um::lrintf(max_hit_points as f32 * f + 0.00001) as i32;
    unit.mHitPoints = if f != 0.0 && v == 0 { 1 } else { v };
}

#[cfg(test)]
#[path = "unit_load_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) use tests::loaded_built_flag;

/// Resolve the launcher before borrowing the unit vector from the same World.
pub(super) fn restore_launcher_class(w: &mut crate::World, id: crate::ids::UnitId, index: u32) {
    let class = if index == 0 || index == u32::MAX {
        None
    } else {
        w.unit_classes().handle_at(index as usize).map(|_| crate::ids::ClassId::new(index as u16))
    };
    if let Some(u) = w.units_mut().get_mut(id) {
        u.complex.mLauncherClass = class;
    }
}
pub(super) fn saved_scale(saved: f32, scenario: bool, class: impl FnOnce() -> Option<f32>) -> f32 {
    if scenario || saved == 0. {
        class().unwrap_or(if saved == 0. { 1. } else { saved })
    } else {
        saved
    }
}
pub(super) fn saved_action(action: u32, find: impl FnOnce(u32) -> bool) -> Option<i64> {
    find(action).then_some(if action == 0 { 5000 } else { i64::from(action as i32) })
}

/// A closed path flag means the tile belongs to the pending list. The original
/// appended the tile even when a failed read left it only partially updated.
pub(super) fn pending_path(file: &mut impl SaveIo, load: impl FnOnce() -> (i32, [i32; 2])) -> (i32, Option<[i32; 2]>) {
    let mut closed = false;
    let r = file.read_bool(&mut closed);
    let (r, tile) = if r == 0 { load() } else { (r, [0, 0]) };
    (r, (!closed).then_some(tile))
}
/// A queue may reconfigure the unit as it loads. Test the live queue count
/// again before each read and discard overflow through the spare queue.
pub(super) fn load_queues<H: SaveIo>(file: &mut H, mut next: impl FnMut(&mut H, u32) -> i32) -> i32 {
    let mut count = 0;
    let mut r = file.read_ulong(&mut count);
    for i in 0..count {
        if r != 0 {
            break;
        }
        r = next(file, i);
    }
    r
}
