//! The units' saves' reads over the world views (the units' state lane, round 1, branch rust-unitstate1): the
//! queries of [`EEUnitSaveOperation`](unit_save.rs) that are a member of the unit, its stats, its class or an object
//! its pointer members name (the maxima, the floats, the collision tile, every id the original computed from a
//! pointer) and the sections whose containers are vectors or the contact list are answered here from the unit in
//! place; the sections write through the host's file primitives with the original's overloads and loop shapes.
//! [`ViewSaveHost`] wraps the C++ callback: everything else (the deques, the goal queues, the composite members'
//! `Save`, the path manager, the file's primitives) is still the C++ host's.
//!
//! The ids are the original's `unsigned long` (`(unsigned long)-1` for none) widened to the io's i64; the effect
//! handles its `(long)` of the `uint32_t` value.

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::unit_load::*;
use crate::units::unit_save::*;
use crate::world::view::{UnitView, WorldRead};

fn read_token() -> WorldRead {
    crate::units::rec::read_token()
}

/// `(unsigned long)-1`, the original's "no unit" id
const NONE: u32 = u32::MAX;

/// A section's values gathered under the read token, then written through the host (no view across its calls).
enum Section {
    /// `long` count, then the `unsigned long` ids (the cargo, the held units)
    Ids(Vec<u32>),
    /// `long` count, then `long`s (the unit variables)
    Longs(Vec<i64>),
    /// `long` count, then (`long` technology, `unsigned long` flag) (the build queue)
    BuildQueue(Vec<(i64, i64)>),
    /// `unsigned long` count, then (`long` x, `long` y) (the bounded path tiles)
    Tiles(Vec<(i64, i64)>),
    /// `unsigned long` count (the list's own), then the `unsigned long` ids (the contacts)
    Contacts(u64, Vec<u32>),
}

/// A unit's `GetUnitID()` (`mUnitID`).
fn id_of(u: &UnitView<'_>) -> u32 {
    u.id()
}

/// Resolves a live or dying unit handle to a [`UnitView`] in `world` (or the global `Units` arena when `None`).
fn unit_view_at<'t>(t: &'t WorldRead, world: Option<&crate::World>, handle: u64) -> Option<UnitView<'t>> {
    match world {
        Some(w) => UnitView::of_handle_in(t, w, handle),
        None => crate::units::rec::unit_view(t, handle),
    }
}

/// Resolves a live or dying [`UnitId`](crate::ids::UnitId) to a [`UnitView`] in `world` (or the global `Units` arena when `None`).
fn unit_view_by_id<'t>(
    t: &'t WorldRead,
    world: Option<&crate::World>,
    id: Option<crate::ids::UnitId>,
) -> Option<UnitView<'t>> {
    let id = id?;
    match world {
        Some(w) => UnitView::of_id_in(t, w, id),
        None => UnitView::of_id(t, id),
    }
}

/// The saved `mUnitID` of the unit referenced by `id` (`(unsigned long)-1` when `None` or absent).
fn unit_id_or_none_by_id(world: Option<&crate::World>, id: Option<crate::ids::UnitId>) -> u32 {
    let Some(id) = id else {
        return NONE;
    };
    match world {
        Some(w) => w.units().get(id).map_or(NONE, |o| o.rts.mUnitID),
        None => crate::units::rec::with_units(|units| units.get(id).map_or(NONE, |o| o.rts.mUnitID)),
    }
}

/// The answer to a query (`EE_UNITS_UNIT_SAVE_MAX`, `_FLOAT`, `_COLLISION_TILE`, `_ID`) of the unit `unit`; None
/// for one the C++ host answers.
pub(crate) fn query(
    t: &WorldRead,
    world: Option<&crate::World>,
    unit: u64,
    op: i32,
    index: u32,
) -> Option<EeUnitsUnitSaveIo> {
    let u = unit_view_at(t, world, unit)?;
    let mut io = EeUnitsUnitSaveIo::default();
    match op {
        EE_UNITS_UNIT_SAVE_MAX if u.is_unit() => {
            io.i = match index {
                EE_UNITS_UNIT_SAVE_MAX_HIT_POINTS => u.stats()?.upgrade().fields.mMaxHitPoints as i64,
                EE_UNITS_UNIT_SAVE_MAX_FLIGHT_TIME => u.stats()?.upgrade().fields.mFlightTime as i64,
                EE_UNITS_UNIT_SAVE_MAX_POWER => u.stats()?.upgrade().fields.mPower as i64,
                _ => {
                    match world {
                        Some(w) => u.class_in(w)?,
                        None => u.class()?,
                    }
                    .unit_class()
                    .fields
                    .mGarrisonCapacity as i64
                }
            }
        }
        EE_UNITS_UNIT_SAVE_FLOAT if u.is_complex() => {
            let c = u.contact_location();
            io.f = match index {
                EE_UNITS_UNIT_SAVE_FLOAT_SCALE => match world {
                    Some(w) => u.model_scale_in(w),
                    None => u.model_scale(),
                },
                EE_UNITS_UNIT_SAVE_FLOAT_CONTACT_X => c[0],
                EE_UNITS_UNIT_SAVE_FLOAT_CONTACT_Y => c[1],
                _ => c[2],
            }
        }
        EE_UNITS_UNIT_SAVE_COLLISION_TILE if u.is_complex() => {
            let (x, y) = u.collision_tile();
            io.i = if index == 0 { x } else { y };
        }
        EE_UNITS_UNIT_SAVE_ID if u.is_complex() => {
            let id: u32 = match index {
                EE_UNITS_UNIT_SAVE_ID_FRAME => u.model_frame() as u32,
                EE_UNITS_UNIT_SAVE_ID_LAUNCHER_CLASS => {
                    match crate::units::rec::class_view(t, u.launcher_class_handle()) {
                        None => 0,
                        Some(c) => c.unit_type() as u32,
                    }
                }
                EE_UNITS_UNIT_SAVE_ID_PATROL_GROUP => match u.patrol_group_handle() {
                    0 => NONE,
                    // a live unit's patrol group is live while it points to it (patrol_group.rs' object)
                    g => crate::units::patrol_group::group_fields(g).id as u32,
                },
                EE_UNITS_UNIT_SAVE_ID_PREVIOUS_PART => unit_id_or_none_by_id(world, u.previous_part_id()),
                EE_UNITS_UNIT_SAVE_ID_NEXT_PART => unit_id_or_none_by_id(world, u.next_part_id()),
                EE_UNITS_UNIT_SAVE_ID_HOME_BASE => unit_id_or_none_by_id(world, u.home_base_id()),
                EE_UNITS_UNIT_SAVE_ID_CONTAINER => match unit_view_by_id(t, world, u.container_id()) {
                    Some(c)
                        if match world {
                            Some(w) => c.class_in(w),
                            None => c.class(),
                        }?
                        .unit_class()
                        .fields
                        .mTransportCapacity
                            != 0 =>
                    {
                        id_of(&c)
                    }
                    _ => NONE,
                },
                EE_UNITS_UNIT_SAVE_ID_COMMAND => u.command_type() as u32,
                EE_UNITS_UNIT_SAVE_ID_GATHERED_RESOURCE => unit_id_or_none_by_id(world, u.gathered_resource_id()),
                EE_UNITS_UNIT_SAVE_ID_LAST_ATTACKER => unit_id_or_none_by_id(world, u.last_attacker_id()),
                EE_UNITS_UNIT_SAVE_ID_OWNER => unit_id_or_none_by_id(world, u.owner_id()),
                EE_UNITS_UNIT_SAVE_ID_MINE => unit_id_or_none_by_id(world, u.mine_id()),
                EE_UNITS_UNIT_SAVE_ID_HERD => match u.herd_handle() {
                    0 => 0,
                    h => u32::from(crate::world::view::herd_id(h)),
                },
                EE_UNITS_UNIT_SAVE_ID_HOLDER => unit_id_or_none_by_id(world, u.holder_id()),
                EE_UNITS_UNIT_SAVE_ID_BEHAVIOR => {
                    u.behavior_id().filter(|b| b.raw() < 8).map_or(8, |b| u32::from(b.raw()))
                }
                EE_UNITS_UNIT_SAVE_ID_LAST_RESOURCE => unit_id_or_none_by_id(world, u.last_resource_id()),
                EE_UNITS_UNIT_SAVE_ID_CONVERSION_EFFECT => {
                    io.i = u.conversion_effect() as i32 as i64;
                    return Some(io);
                }
                EE_UNITS_UNIT_SAVE_ID_HEAL_EFFECT => {
                    io.i = u.heal_effect() as i32 as i64;
                    return Some(io);
                }
                _ => NONE,
            };
            io.i = id as i64;
        }
        _ => return None,
    }
    Some(io)
}

/// The values of a section the views answer (None: the C++ host's section).
fn section(t: &WorldRead, world: Option<&crate::World>, unit: u64, index: u32) -> Option<Section> {
    let u = unit_view_at(t, world, unit)?;
    if !u.is_complex() {
        return None;
    }
    let ids = |handles: Vec<u64>| -> Option<Vec<u32>> {
        handles.into_iter().map(|h| unit_view_at(t, world, h).map(|o| id_of(&o))).collect()
    };
    let ids_from_unit_ids = |unit_ids: &[Option<crate::ids::UnitId>]| -> Option<Vec<u32>> {
        unit_ids
            .iter()
            .map(|&oid| {
                let id = oid?;
                let v = match world {
                    Some(w) => UnitView::of_id_in(t, w, id)?,
                    None => UnitView::of_id(t, id)?,
                };
                Some(id_of(&v))
            })
            .collect()
    };
    Some(match index {
        EE_UNITS_UNIT_SAVE_SECTION_BUILD_QUEUE => Section::BuildQueue(u.build_queue()),
        EE_UNITS_UNIT_SAVE_SECTION_CARGO => Section::Ids(ids_from_unit_ids(&u.complex_fields().mCargo)?),
        EE_UNITS_UNIT_SAVE_SECTION_HELD_UNITS => Section::Ids(ids_from_unit_ids(u.held_unit_ids())?),
        EE_UNITS_UNIT_SAVE_SECTION_UNIT_VARIABLES => Section::Longs(u.unit_variables()),
        EE_UNITS_UNIT_SAVE_SECTION_BOUNDED_PATH_TILES => Section::Tiles(u.bounded_path_tiles()),
        EE_UNITS_UNIT_SAVE_SECTION_CONTACTS => {
            let (count, handles) = match world {
                Some(w) => u.contacts_in(w),
                None => u.contacts(),
            };
            Section::Contacts(count, ids(handles)?)
        }
        _ => return None,
    })
}

/// The C++ host with the view answers in front of it.
pub(crate) struct ViewSaveHost<'a, H: SaveHost> {
    pub(crate) inner: &'a mut H,
    /// the unit's handle (its `RTSUnit*`)
    pub(crate) unit: u64,
}

impl<H: SaveHost> ViewSaveHost<'_, H> {
    fn write(&mut self, op: i32, v: i64) -> i32 {
        self.inner.op(op, 0, &mut EeUnitsUnitSaveIo { i: v, ..Default::default() })
    }
    fn long(&mut self, v: i64) -> i32 {
        self.write(EE_UNITS_UNIT_SAVE_WRITE_LONG, v)
    }
    fn ulong(&mut self, v: i64) -> i32 {
        self.write(EE_UNITS_UNIT_SAVE_WRITE_ULONG, v)
    }

    /// A section with the original's loop: the count's result, then the elements while each result is 0.
    fn write_section(&mut self, s: Section) -> i32 {
        match s {
            Section::Ids(v) => {
                let mut r = self.long(v.len() as i64);
                for id in v {
                    if r != 0 {
                        break;
                    }
                    r = self.ulong(id as i64);
                }
                r
            }
            Section::Longs(v) => {
                let mut r = self.long(v.len() as i64);
                for x in v {
                    if r != 0 {
                        break;
                    }
                    r = self.long(x);
                }
                r
            }
            Section::BuildQueue(v) => {
                let mut r = self.long(v.len() as i64);
                for (tech, flag) in v {
                    if r != 0 {
                        break;
                    }
                    r = self.long(tech);
                    if r == 0 {
                        // `unsigned long theSecond = mFlag` (a long)
                        r = self.ulong(flag as i32 as u32 as i64);
                    }
                }
                r
            }
            Section::Tiles(v) => {
                let mut r = self.ulong(v.len() as u32 as i64);
                for (x, y) in v {
                    if r != 0 {
                        break;
                    }
                    r = self.long(x);
                    if r == 0 {
                        r = self.long(y);
                    }
                }
                r
            }
            Section::Contacts(count, v) => {
                let mut r = self.ulong(count as u32 as i64);
                for id in v {
                    if r != 0 {
                        break;
                    }
                    r = self.ulong(id as i64);
                }
                r
            }
        }
    }
    pub(crate) fn run_section(&mut self, world: Option<&crate::World>, index: u32) -> Option<i32> {
        let s = section(&read_token(), world, self.unit, index)?;
        Some(self.write_section(s))
    }
    pub(crate) fn run_op(
        &mut self,
        world: Option<&crate::World>,
        action: i32,
        index: u32,
        io: &mut EeUnitsUnitSaveIo,
    ) -> i32 {
        match action {
            EE_UNITS_UNIT_SAVE_MAX
            | EE_UNITS_UNIT_SAVE_FLOAT
            | EE_UNITS_UNIT_SAVE_COLLISION_TILE
            | EE_UNITS_UNIT_SAVE_ID => {
                let answer = query(&read_token(), world, self.unit, action, index);
                if let Some(a) = answer {
                    *io = a;
                    return 0;
                }
            }
            EE_UNITS_UNIT_SAVE_SECTION => {
                if let Some(r) = self.run_section(world, index) {
                    return r;
                }
            }
            _ => {}
        }
        self.inner.op(action, index, io)
    }
}

impl<H: SaveHost> SaveHost for ViewSaveHost<'_, H> {
    fn op(&mut self, op: i32, index: u32, io: &mut EeUnitsUnitSaveIo) -> i32 {
        self.run_op(None, op, index, io)
    }
}

// ---- the loads' plain stores (unit_load.rs `EE_UNITS_UNIT_LOAD_SET`)

/// Resolves the launcher class id for `EE_UNITS_UNIT_LOAD_SET_LAUNCHER_CLASS` before borrowing `Units`.
fn resolve_launcher_class(v: u32) -> Option<crate::ids::ClassId> {
    if v == 0 || v == u32::MAX {
        None
    } else {
        crate::world::unit_class::class_handle_at(v as usize).map(|_| crate::ids::ClassId::new(v as u16))
    }
}

/// Applies one plain load store to `u`; false for cases handled by the C++ host.
fn load_set_unit(
    u: &mut crate::world::unit::Unit,
    index: u32,
    io: &EeUnitsUnitSaveIo,
    launcher_class: Option<crate::ids::ClassId>,
) -> bool {
    if u.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
        return false;
    }
    let v = io.i as u32;
    match index {
        EE_UNITS_UNIT_LOAD_SET_DEFAULT_BEHAVIOR => {
            u.complex.mBehavior = crate::world::unit_fields::behavior_id_from_index(5);
        }
        EE_UNITS_UNIT_LOAD_SET_FRAME => {
            u.physical_model.frame = v;
        }
        EE_UNITS_UNIT_LOAD_SET_COLLISION_TILE_X => {
            u.complex.mCollisionTile.mX = io.i as i32;
        }
        EE_UNITS_UNIT_LOAD_SET_COLLISION_TILE_Y => {
            u.complex.mCollisionTile.mY = io.i as i32;
        }
        EE_UNITS_UNIT_LOAD_SET_LAUNCHER_CLASS => {
            u.complex.mLauncherClass = launcher_class;
        }
        EE_UNITS_UNIT_LOAD_SET_PATROL_GROUP => {
            u.complex.mPatrolGroup = None;
            u.pending_load_refs_mut().patrol_group = v;
        }
        EE_UNITS_UNIT_LOAD_SET_PREVIOUS_PART => {
            u.complex.mPreviousPart = None;
            u.pending_load_refs_mut().previous_part = v;
        }
        EE_UNITS_UNIT_LOAD_SET_NEXT_PART => {
            u.complex.mNextPart = None;
            u.pending_load_refs_mut().next_part = v;
        }
        EE_UNITS_UNIT_LOAD_SET_HOME_BASE => {
            u.complex.mHomeBase = None;
            u.pending_load_refs_mut().home_base = v;
        }
        EE_UNITS_UNIT_LOAD_SET_CONTAINER => {
            u.complex.mContainer = None;
            u.pending_load_refs_mut().container = v;
        }
        EE_UNITS_UNIT_LOAD_SET_GATHERED_RESOURCE => {
            u.complex.mGatheredResource = None;
            u.pending_load_refs_mut().gathered_resource = v;
        }
        EE_UNITS_UNIT_LOAD_SET_LAST_ATTACKER => {
            u.complex.mLastAttacker = None;
            u.pending_load_refs_mut().last_attacker = v;
        }
        EE_UNITS_UNIT_LOAD_SET_OWNER => {
            u.complex.mOwner = None;
            u.pending_load_refs_mut().owner = v;
        }
        EE_UNITS_UNIT_LOAD_SET_MINE => {
            u.complex.mMine = None;
            u.pending_load_refs_mut().mine = v;
        }
        EE_UNITS_UNIT_LOAD_SET_MINE_UNSET => {
            u.complex.mMine = None;
            u.pending_load_refs_mut().mine = u32::MAX;
        }
        EE_UNITS_UNIT_LOAD_SET_HERD => {
            u.complex.mHerd = crate::ids::HerdHandle::from_raw(v as usize);
        }
        EE_UNITS_UNIT_LOAD_SET_HOLDER => {
            u.complex.mHolder = None;
            u.pending_load_refs_mut().holder = v;
        }
        EE_UNITS_UNIT_LOAD_SET_BEHAVIOR => {
            u.complex.mBehavior = None;
            u.pending_load_refs_mut().behavior = v;
        }
        EE_UNITS_UNIT_LOAD_SET_LAST_RESOURCE => {
            u.complex.mLastResource = None;
            u.pending_load_refs_mut().last_resource = v;
        }
        _ => return false,
    }
    true
}

/// Applies one plain load store to `id` in `world`.
#[cfg(test)]
pub(crate) fn load_set_in(
    world: &mut crate::World,
    id: crate::ids::UnitId,
    index: u32,
    io: &EeUnitsUnitSaveIo,
) -> bool {
    let launcher_class =
        if index == EE_UNITS_UNIT_LOAD_SET_LAUNCHER_CLASS { resolve_launcher_class(io.i as u32) } else { None };
    world.units_mut().get_mut(id).is_some_and(|u| load_set_unit(u, index, io, launcher_class))
}

/// The load's plain member stores into the unit being loaded (`EEComplexUnitLoad`'s set cases that are one store);
/// false for one the C++ host does (a method, a reference count, the class's action, the scale's rule).
fn load_set(unit: u64, index: u32, io: &EeUnitsUnitSaveIo) -> bool {
    let launcher_class =
        if index == EE_UNITS_UNIT_LOAD_SET_LAUNCHER_CLASS { resolve_launcher_class(io.i as u32) } else { None };
    crate::units::rec::with_unit_mut(unit, |u| load_set_unit(u, index, io, launcher_class)).unwrap_or(false)
}

/// The C++ host with the load's plain stores in front of it.
pub(crate) struct ViewLoadHost<'a, H: SaveHost> {
    pub(crate) inner: &'a mut H,
    /// the unit's handle (its `RTSUnit*`)
    pub(crate) unit: u64,
}

impl<H: SaveHost> SaveHost for ViewLoadHost<'_, H> {
    fn op(&mut self, op: i32, index: u32, io: &mut EeUnitsUnitSaveIo) -> i32 {
        if op == EE_UNITS_UNIT_LOAD_SET && load_set(self.unit, index, io) {
            return 0;
        }
        self.inner.op(op, index, io)
    }

    fn register_live_state(&mut self, state: crate::units::dop_load::EeUnitsLiveState) {
        self.inner.register_live_state(state);
    }
}

#[cfg(test)]
#[path = "unit_save_views_tests.rs"]
mod tests;
