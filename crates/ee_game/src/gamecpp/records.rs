//! The Rust records the C++ game objects derive from, at the world layout's offsets (ee_sim world layout.rs:
//! `EEWorldLayoutRegister` registers them from the build's own `static_cast`s): a unit's `EeUnitsRtsUnitFields`,
//! `EeUnitsUnitFields` and `EeUnitsComplexUnitFields`, a class's `EeUnitsUnitClassFields`, a player's
//! `EeUnitsRtsPlayerFields`, `EeUnitsPlayerSaved` and `EeUnitsPlayerFields` (were EEGameOps.cpp's `UnRts`,
//! `UnFields`, `CxFields`, `UcFields`, `PlRts`, `PlSaved` and `PlFields` cases: one cast each). A player's records
//! are at its head's offsets (ee_sim world heads.rs `PlayerHead`), not layout entries.

use crate::rts::physics::EeRtsPhysicsFields;
use ee_sim::app::options_fields::{EeAppOptionsFields, EeAppOptionsPlayerFields};
use ee_sim::cp::town::EeTownFields;
use ee_sim::units::physics_save::EeUnitsPhysicsSaved;
use ee_sim::world::heads::{
    CalamityHead, EnvironmentManagerHead, GameOptionsHead, GameOptionsPlayerHead, GameStateHead,
};
use ee_sim::world::player::Player;
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};
use ee_sim::world::stats_fields::{EeUnitsUnitClassUpgradeFields, EeUnitsUnitClassUpgradeLinks};
use ee_sim::world::unit::Unit;
use ee_sim::world::unit_class_fields::{EeUnitsUnitClassFields, EeUnitsUnitClassLinks};
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

use super::P;

/// The record at a head's `offset` in `object` (ee_sim world heads.rs: an `offset_of!`, checked at start-up).
fn at_head<T>(object: P, offset: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(object + offset)
}

/// Mutable reference to the record at `offset` in live handle `object`.
pub(crate) fn at_head_mut<'a, T>(object: P, offset: usize) -> &'a mut T {
    // SAFETY: the caller holds a live object handle for the record's layout offset.
    unsafe { &mut *at_head(object, offset) }
}

/// Borrows a live typed raw pointer as `&mut T` (type inferred from `ptr`).
pub(crate) fn ref_mut<'a, T>(ptr: *mut T) -> &'a mut T {
    at_head_mut(ptr as P, 0)
}

/// Borrows a live typed raw pointer as `&T` (type inferred from `ptr`).
pub(crate) fn ref_of<'a, T>(ptr: *const T) -> &'a T {
    // SAFETY: the caller supplies a live, aligned record for the read.
    // Other readers may hold shared borrows of the same record.
    unsafe { &*ptr }
}

/// Acquires a `WorldRead` token on a thread that already holds the world lock (or on the simulation thread).
pub(crate) fn world_read() -> ee_sim::world::WorldRead {
    // SAFETY: `ee_game` callers run on the simulation thread or on the UI thread under the world read/write lock.
    {
        ee_sim::world::WorldRead::begin()
    }
}

/// A calamity's plain members (`EeCalamityFields`, its first base).
pub fn cal_fields(c: P) -> *mut ee_sim::tech::calamity_record::EeCalamityFields {
    at_head(c, core::mem::offset_of!(CalamityHead, fields))
}

/// A calamity's last members (`EeCalamityTail`: the effect generations, the tile; game core round 25).
pub fn cal_tail<'a>(c: P) -> &'a mut ee_sim::tech::calamity_record::EeCalamityTail {
    at_head_mut(c, core::mem::offset_of!(CalamityHead, tail))
}

/// A calamity's plain members (`EeCalamityFields`).
pub fn cal_mut<'a>(c: P) -> &'a mut ee_sim::tech::calamity_record::EeCalamityFields {
    at_head_mut(c, core::mem::offset_of!(CalamityHead, fields))
}

/// A calamity class's record (`EeCalamityClassFields`).
pub fn kl_mut<'a>(kl: P) -> &'a mut ee_sim::tech::calamity_class::EeCalamityClassFields {
    at_head_mut(kl, 0)
}

/// The environment manager's numbers (`EeEnvironmentFields`).
pub fn env_mut<'a>(m: P) -> &'a mut ee_sim::records::EeEnvironmentFields {
    at_head_mut(m, core::mem::offset_of!(EnvironmentManagerHead, fields))
}

/// The game state's plain members (`EeGameStateFields`).
pub fn state_mut<'a>(st: P) -> &'a mut ee_sim::records::EeGameStateFields {
    at_head_mut(st, core::mem::offset_of!(GameStateHead, fields))
}

/// Game options' plain members (`EeAppOptionsFields`).
pub fn opt_mut<'a>(opt: P) -> &'a mut EeAppOptionsFields {
    at_head_mut(opt, core::mem::offset_of!(GameOptionsHead, fields))
}

/// A game options slot's plain members (`EeAppOptionsPlayerFields`).
pub fn opt_player_mut<'a>(slot: P) -> &'a mut EeAppOptionsPlayerFields {
    at_head_mut(slot, core::mem::offset_of!(GameOptionsPlayerHead, fields))
}

/// The world's game options' plain members.
pub fn world_options_mut<'a>(w: P) -> &'a mut EeAppOptionsFields {
    opt_mut(world_options_ptr(w))
}

/// A unit's `RTSUnit` record.
pub fn un_rts_mut<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    at_head_mut(u, core::mem::offset_of!(Unit, rts))
}

/// A unit class's record (mutable).
pub fn uc_mut<'a>(uc: P) -> &'a mut EeUnitsUnitClassFields {
    at_head_mut(uc, core::mem::offset_of!(ee_sim::world::UnitClass, fields))
}

/// A player's `RTSPlayer` record.
pub fn pl_rts_mut<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    at_head_mut(pl, core::mem::offset_of!(Player, rts))
}

/// A player's saved members (mutable).
pub fn pl_saved_mut<'a>(pl: P) -> &'a mut EeUnitsPlayerSaved {
    at_head_mut(pl, core::mem::offset_of!(Player, saved))
}

/// A player's other plain members.
pub fn pl_fields_mut<'a>(pl: P) -> &'a mut EeUnitsPlayerFields {
    at_head_mut(pl, core::mem::offset_of!(Player, fields))
}

/// A calamity's remembered tile (x, y).
pub fn cal_tile(c: P) -> [u32; 2] {
    let t = cal_tail(c).mTilePlaceHolder1;
    [t.mX, t.mY]
}

/// A calamity class's record (`EECalamityClass`'s only base and its only data: no vtable, no member of its own, so the
/// record is at the class's address; game core round 25, was the KlFields case).
pub fn kl_fields(kl: P) -> *mut ee_sim::tech::calamity_class::EeCalamityClassFields {
    kl as *mut _
}

/// The environment manager's numbers (`EeEnvironmentFields`, after `FSPersistent`).
pub fn env_fields(m: P) -> *mut ee_sim::records::EeEnvironmentFields {
    at_head(m, core::mem::offset_of!(EnvironmentManagerHead, fields))
}

/// The game state's plain members (`EeGameStateFields`, after `TSLockable`).
pub fn state_fields(st: P) -> *mut ee_sim::records::EeGameStateFields {
    at_head(st, core::mem::offset_of!(GameStateHead, fields))
}

/// Game options' plain members (`EeAppOptionsFields`, the first base of `EEGameOptions`).
pub fn opt_fields(opt: P) -> *mut EeAppOptionsFields {
    at_head(opt, core::mem::offset_of!(GameOptionsHead, fields))
}

/// A game options slot's plain members (`EeAppOptionsPlayerFields`, the first base of `EEGameOptionsPlayer`).
pub fn opt_player_fields(slot: P) -> *mut EeAppOptionsPlayerFields {
    at_head(slot, core::mem::offset_of!(GameOptionsPlayerHead, fields))
}

/// The world's game options (`&w->mGameOptions`, an `EEGameOptions*`).
pub fn world_options_ptr(w: P) -> P {
    w + core::mem::offset_of!(super::global_objects::WorldM, mGameOptions)
}

/// The world's game options' plain members.
pub fn world_options_at(w: P) -> *mut EeAppOptionsFields {
    opt_fields(world_options_ptr(w))
}

/// `&st->mGameOptions` (a game state's `EEGameOptions`; every `EEGameState` has gGameState's layout, global_objects.rs).
pub fn state_options_ptr(st: P) -> P {
    st + super::global_objects::STATE_OPTIONS
}

/// A game state's options' plain members.
pub fn state_options<'a>(st: P) -> &'a mut EeAppOptionsFields {
    opt_mut(state_options_ptr(st))
}

/// `gGameState.mGameOptions`' plain members.
pub fn g_state_options<'a>() -> &'a mut EeAppOptionsFields {
    state_options(super::global_objects::state())
}

/// A unit's `RTSUnit` record.
pub fn un_rts(u: P) -> *mut EeUnitsRtsUnitFields {
    at_head(u, core::mem::offset_of!(Unit, rts))
}

/// An `EEUnit`'s record.
pub fn un_fields(u: P) -> *mut EeUnitsUnitFields {
    at_head(u, core::mem::offset_of!(Unit, unit))
}

/// An `EEComplexUnit`'s record.
pub fn cx_fields(cx: P) -> *mut EeUnitsComplexUnitFields {
    at_head(cx, core::mem::offset_of!(Unit, complex))
}

/// A short-lived snapshot of the published game slots, including players
/// being staged before installation into the simulation arena. Consume it
/// before calls which can load or replace players.
#[derive(Default)]
pub(crate) struct PlayerRoster {
    slots: [P; ee_sim::world::view::EE_WORLD_PLAYER_SLOTS],
    pub count: u32,
    pub current_index: i32,
    pub cinematic: bool,
}

impl PlayerRoster {
    pub fn capture() -> Self {
        let token = world_read();
        let Some(view) = ee_sim::world::WorldView::global(&token) else { return Self::default() };
        let rts = view.rts().get();
        let fields = view.fields().get();
        Self {
            slots: rts.mPlayers.map(|p| p as P),
            count: rts.mNumPlayers,
            current_index: fields.mCurrentPlayer,
            cinematic: fields.mInCinematic,
        }
    }

    pub fn at(&self, index: i64) -> P {
        usize::try_from(index).ok().and_then(|i| self.slots.get(i)).copied().unwrap_or(0)
    }

    pub fn current(&self) -> P {
        self.at(i64::from(self.current_index))
    }
}

#[test]
fn roster_preserves_staged_slots_and_rejects_out_of_range_indices() {
    let mut players = PlayerRoster { count: 2, current_index: 16, ..Default::default() };
    players.slots[16] = 42;
    assert_eq!(players.current(), 42);
    assert_eq!(players.at(17), 0);
    assert_eq!(players.at(i64::MAX), 0);
    players.current_index = -1;
    assert_eq!(players.current(), 0);
}

pub(crate) enum ClassKey {
    Index(usize),
    Handle(P),
}

impl ClassKey {
    fn resolve<'a>(&self, world: &'a ee_sim::World) -> Option<&'a ee_sim::world::UnitClass> {
        match *self {
            Self::Index(index) => world.class(ee_sim::ids::ClassId::new(u16::try_from(index).ok()?)),
            Self::Handle(handle) => world.unit_classes().by_handle(handle as u64),
        }
    }
}

/// Read the class in the same world that validates its slot or handle.
/// The projection must not call back into the simulation.
pub(crate) fn read_class<R>(key: ClassKey, read: impl FnOnce(&ee_sim::world::UnitClass) -> R) -> Option<R> {
    crate::sim_world::with_world(|world| key.resolve(world).map(read))
}

pub(crate) fn with_class_at<R>(k: usize, read: impl FnOnce(ee_sim::world::view::ClassView<'_>) -> R) -> Option<R> {
    read_class(ClassKey::Index(k), |class| read(ee_sim::world::ClassView::from_class(class)))
}

#[cfg(not(test))]
pub(crate) fn try_with_class<R>(handle: P, read: impl FnOnce(&ee_sim::world::UnitClass) -> R) -> Option<R> {
    read_class(ClassKey::Handle(handle), read)
}

#[test]
fn class_lookup_uses_the_supplied_world_and_rejects_truncated_indices() {
    let mut world = ee_sim::World::new();
    let id = ee_sim::ids::ClassId::new(1);
    let handle = world.unit_classes_mut().insert(id, ee_sim::world::UnitClass::new());
    assert_eq!(ClassKey::Index(1).resolve(&world).unwrap().as_handle(), handle);
    assert!(ClassKey::Index(65537).resolve(&world).is_none());
    assert!(ClassKey::Handle(handle as P).resolve(&ee_sim::World::new()).is_none());
    world.unit_classes_mut().insert(id, ee_sim::world::UnitClass::new());
    assert!(ClassKey::Handle(handle as P).resolve(&world).is_none());
}

/// `gUnitClassTable[k]` (0 for an empty slot or past the table).
pub fn uc_at(k: usize) -> P {
    with_class_at(k, |c| c.handle() as P).unwrap_or(0)
}

/// An `EEUnitClass`'s record.
pub fn uc_fields(uc: P) -> *mut EeUnitsUnitClassFields {
    at_head(uc, core::mem::offset_of!(ee_sim::world::UnitClass, fields))
}

/// Raw pointer to a `UnitClass` from its handle (null for 0).
pub fn class_ptr(uc: P) -> *const ee_sim::world::UnitClass {
    at_head(uc, 0)
}

/// Raw pointer to a `UnitClassUpgrade` from its handle (null for 0).
pub fn upgrade_ptr(up: P) -> *const ee_sim::world::UnitClassUpgrade {
    at_head(up, 0)
}

/// A player's `RTSPlayer` record.
pub fn pl_rts(pl: P) -> *mut EeUnitsRtsPlayerFields {
    at_head(pl, core::mem::offset_of!(Player, rts))
}

/// A player's saved numbers.
pub fn pl_saved(pl: P) -> *mut EeUnitsPlayerSaved {
    at_head(pl, core::mem::offset_of!(Player, saved))
}

/// A player's other plain members.
pub fn pl_fields(pl: P) -> *mut EeUnitsPlayerFields {
    at_head(pl, core::mem::offset_of!(Player, fields))
}

/// Computer player `c`'s record (`EeCpFields`), mutable.
pub fn cp_fields_mut<'a>(c: P) -> &'a mut ee_sim::cp::fields::EeCpFields {
    &mut at_head_mut::<Player>(c, 0).computer.as_deref_mut().expect("cp_fields: player is not a computer player").fields
}

/// `gWorld.mGameOptions` (an `EEGameOptions`: the record at its address).
pub fn world_options() -> *mut crate::app::game_options::EeAppOptionsFields {
    opt_fields(world_options_ptr(g_world()))
}

// ---- round 18, fork B: the records as references, for readers that hold the object live across the read (no C++
// call in between)

/// A unit's `RTSUnit` record ([`un_rts`]).
pub fn rts<'a>(u: P) -> &'a EeUnitsRtsUnitFields {
    un_rts_mut(u)
}

/// Runs `f` with read access to the `Units` arena (never hold across host callbacks or `UnitView::of_id`).
pub fn with_units<R>(f: impl FnOnce(&ee_sim::world::unit::Units) -> R) -> R {
    crate::sim_world::with_world(|w| f(w.units()))
}

/// Resolves a unit handle to its arena [`ee_sim::ids::UnitId`] inside an already-held `Units` borrow.
pub fn unit_id_in(units: &ee_sim::world::unit::Units, handle: u64) -> Option<ee_sim::ids::UnitId> {
    (handle != 0).then(|| units.id_of_handle(handle)).flatten()
}

/// Resolves a unit handle to its arena [`ee_sim::ids::UnitId`], if registered.
pub fn arena_unit_id(handle: u64) -> Option<ee_sim::ids::UnitId> {
    (handle != 0).then(|| with_units(|units| unit_id_in(units, handle))).flatten()
}

/// Safe `UnitView` lookup for any unit registered in the `Units` arena.
pub fn arena_unit_view<'t>(t: &'t ee_sim::world::WorldRead, handle: u64) -> Option<ee_sim::world::UnitView<'t>> {
    let id = arena_unit_id(handle)?;
    ee_sim::world::UnitView::of_id(t, id)
}

/// Runs `f` on the `Unit` in the `Units` arena for `u` if present (never hold across host or `with_store` calls).
pub fn try_with_unit<R>(u: P, f: impl FnOnce(&ee_sim::world::unit::Unit) -> R) -> Option<R> {
    with_units(|units| unit_id_in(units, u as u64).and_then(|id| units.get(id)).map(f))
}

/// Runs `f` on the live `Unit` in the `Units` arena for `u` (never hold across host or `with_store` calls).
pub fn with_unit<R>(u: P, f: impl FnOnce(&ee_sim::world::unit::Unit) -> R) -> R {
    try_with_unit(u, f).expect("live unit")
}

/// Runs `f` with mutable access to the `Units` arena (never hold across host callbacks or `UnitView::of_id`).
pub fn with_units_mut<R>(f: impl FnOnce(&mut ee_sim::world::unit::Units) -> R) -> R {
    crate::sim_world::with_world_mut(|w| f(w.units_mut()))
}

/// Runs `f` mutably on the live `Unit` in the `Units` arena for `u` (never hold across host or `with_store` calls).
pub fn with_unit_mut<R>(u: P, f: impl FnOnce(&mut ee_sim::world::unit::Unit) -> R) -> R {
    with_units_mut(|units| {
        let id = unit_id_in(units, u as u64).expect("live unit");
        f(units.get_mut(id).expect("live unit"))
    })
}

/// Walks a complex unit's `mPreviousPart` chain to its outermost carrier and its [`ee_sim::ids::UnitId`].
pub fn outer_part_with_id_in(
    units: &ee_sim::world::unit::Units,
    id: ee_sim::ids::UnitId,
    unit: P,
) -> (P, ee_sim::ids::UnitId) {
    let Some(mut cur_id) = units.get(id).and_then(|u| u.unit.mComplexUnit) else {
        return (unit, id);
    };
    while let Some(prev_id) = units.get(cur_id).expect("live carrier").complex.mPreviousPart {
        cur_id = prev_id;
    }
    let cur = units.handle_of(cur_id).expect("live carrier") as P;
    (cur, cur_id)
}

/// Resolves an `Option<UnitId>` to its transitional handle (`0` when `None` or absent).
pub fn unit_handle_opt(id: Option<ee_sim::ids::UnitId>) -> P {
    let Some(id) = id else {
        return 0;
    };
    with_units(|units| units.handle_of(id).unwrap_or(0) as P)
}

/// `u->mComplexUnit` as a transitional handle (`0` when `u == 0` or not a complex unit).
pub fn complex_of(u: P) -> P {
    if u == 0 {
        return 0;
    }
    with_units(|units| units.get_by_handle(u as u64).map_or(0, |unit| units.handle_of_opt(unit.unit.mComplexUnit) as P))
}

/// `u->mComplexUnit` as an opaque pointer (`null` when `u == 0` or not a complex unit).
pub fn complex_ptr(u: P) -> *mut core::ffi::c_void {
    core::ptr::with_exposed_provenance_mut(complex_of(u))
}

/// Walks a complex unit's `mPreviousPart` chain to its outermost carrier inside an already-held `Units` borrow.
pub fn outer_part_in(units: &ee_sim::world::unit::Units, unit: P) -> P {
    let Some(id) = unit_id_in(units, unit as u64) else {
        return unit;
    };
    outer_part_with_id_in(units, id, unit).0
}

/// An active RTS ID uses the reload-aware registry. An existing unit handle can
/// also identify a dying unit still held by the caller.
pub(crate) enum UnitKey {
    Handle(P),
    Active(u32),
}

/// Resolve the unit and all associated records under one shared borrow.
/// Return copied facts before any callback that might update the world.
pub(crate) fn read_unit<R>(key: UnitKey, read: impl FnOnce(&ee_sim::World, &Unit) -> Option<R>) -> Option<R> {
    if matches!(key, UnitKey::Handle(0)) {
        return None;
    }
    crate::sim_world::with_world(|world| {
        let unit = match key {
            UnitKey::Handle(handle) => world.units().get_by_handle(handle as u64),
            UnitKey::Active(id) => ee_sim::units::ffi::resolve_unit_in(world, id),
        }?;
        read(world, unit)
    })
}

/// `u->mPlayer` as a transitional handle (`0` when `None` or absent).
pub fn unit_player(u: P) -> P {
    read_unit(UnitKey::Handle(u), |world, unit| Some(world.player_handle(unit.rts.mPlayer?) as P)).unwrap_or(0)
}

/// Preserve staged player handles while reading the class of the same unit.
pub(crate) fn owner_and_type(u: P) -> Option<(P, u32)> {
    read_unit(UnitKey::Handle(u), |world, unit| {
        let owner = unit.rts.mPlayer.map_or(0, |id| world.player_handle(id) as P);
        Some((owner, world.class(unit.unit.mUnitClass?)?.fields.mUnitType))
    })
}

/// Resolves an `Option<ClassId>` to its class handle (`0` when `None` or absent) without locking `World`.
pub fn class_handle(cid: Option<ee_sim::ids::ClassId>) -> P {
    cid.and_then(|c| ee_sim::world::unit_class::class_handle_at(c.index())).unwrap_or(0) as P
}

/// Read the class while its unit and class table are borrowed together.
/// Finish the read before calling back into the game or simulation.
pub(crate) fn try_with_unit_class<R>(u: P, read: impl FnOnce(&ee_sim::world::UnitClass) -> R) -> Option<R> {
    read_unit(UnitKey::Handle(u), |world, unit| world.class(unit.unit.mUnitClass?).map(read))
}

/// `u->mUnitClass` as a transitional handle (`0` when `None` or absent).
pub fn unit_class(u: P) -> P {
    try_with_unit_class(u, |class| class.as_handle() as P).unwrap_or(0)
}

/// `u->mTile` as a transitional handle (`0` when `None` or absent).
pub fn unit_tile(u: P) -> P {
    read_unit(UnitKey::Handle(u), |world, unit| {
        world.map()?.tile_at_pos(unit.rts.mTile?).map(|tile| tile.as_handle() as P)
    })
    .unwrap_or(0)
}

/// Snapshot the complex part's transform for placement and aiming.
pub(crate) fn complex_location(unit: P) -> ee_base::math::types::GeTransformation {
    read_unit(UnitKey::Handle(unit), |world, u| Some(world.units().get(u.unit.mComplexUnit?)?.physical_model.location))
        .expect("live complex unit")
}

/// `unit->mComplexUnit->mUnitClass` resolved via the `Units` arena.
pub fn unit_complex_class(unit: P) -> P {
    read_unit(UnitKey::Handle(unit), |world, unit| {
        let complex = world.units().get(unit.unit.mComplexUnit?)?;
        Some(world.class(complex.unit.mUnitClass?)?.as_handle() as P)
    })
    .unwrap_or(0)
}

/// `static_cast<EEUnit*>(unit->mNext)`: the owner's next unit (0 at the end).
pub fn unit_next(u: P) -> P {
    with_units(|units| units.get_by_handle(u as u64).map_or(0, |unit| units.handle_of_opt(unit.rts.mNext) as P))
}

/// `unit->mTileNode->mNext` (`which` 0) or `->mPrev` (1): the unit's neighbours in the world's chain.
fn tile_link(u: P, which: usize) -> P {
    try_with_unit(u, |unit| {
        let Some(link) = unit.tile_node else {
            return 0;
        };
        if which == 0 {
            link.next
        } else {
            link.prev
        }
    })
    .unwrap_or(0)
}

/// `static_cast<EEUnit*>(unit->mTileNode->mNext)`
pub fn unit_tile_next(u: P) -> P {
    tile_link(u, 0)
}

/// `static_cast<EEUnit*>(unit->mTileNode->mPrev)`
pub fn unit_tile_prev(u: P) -> P {
    tile_link(u, 1)
}

/// `player->IsHuman()` (its kind tag)
pub fn player_is_human(p: P) -> bool {
    ee_sim::units::player_kind::kind_of(p as u64) == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human
}

/// An `EEUnit`'s record ([`un_fields`]).
pub fn un<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    at_head_mut(u, core::mem::offset_of!(Unit, unit))
}

/// `EEUnitClass::IsSidePart(gate)`: the gate's last part with one before it, or its middle part (second to last
/// with one before it).
pub fn gate_is_side_part(gate: P) -> bool {
    with_units(|units| {
        let gid = unit_id_in(units, gate as u64).expect("live gate");
        let g = units.get(gid).expect("live gate");
        let (next, previous) = (g.complex.mNextPart, g.complex.mPreviousPart);
        previous.is_some()
            && match next {
                None => true,
                Some(nid) => units.get(nid).expect("live gate next").complex.mNextPart.is_none(),
            }
    })
}

/// An `EEComplexUnit`'s record ([`cx_fields`]).
pub fn cx<'a>(c: P) -> &'a mut EeUnitsComplexUnitFields {
    at_head_mut(c, core::mem::offset_of!(Unit, complex))
}

/// A unit class's record ([`uc_fields`]).
pub fn uc<'a>(c: P) -> &'a EeUnitsUnitClassFields {
    uc_mut(c)
}

/// A unit class's pointer members (`EeUnitsUnitClassLinks`).
pub fn uc_links<'a>(c: P) -> &'a EeUnitsUnitClassLinks {
    &at_head_mut::<ee_sim::world::UnitClass>(c, 0).links
}

/// An `EEUnitClassUpgrade`'s plain record (a unit's `mStats`).
pub fn stats<'a>(s: P) -> &'a EeUnitsUnitClassUpgradeFields {
    &at_head_mut::<ee_sim::world::UnitClassUpgrade>(s, 0).fields
}

/// `player->GetUpgrade(unit_type)` (`mUnitClassUpgrades[unit_type]`).
pub fn player_upgrade(player: P, unit_type: u32) -> P {
    ee_sim::units::player_upgrades::at(player as u64, unit_type as usize) as P
}

/// An `EEUnitClassUpgrade`'s pointer members.
pub fn stats_links<'a>(s: P) -> &'a EeUnitsUnitClassUpgradeLinks {
    &at_head_mut::<ee_sim::world::UnitClassUpgrade>(s, 0).links
}

/// A player's saved numbers ([`pl_saved`]).
pub fn saved<'a>(pl: P) -> &'a mut EeUnitsPlayerSaved {
    at_head_mut(pl, core::mem::offset_of!(Player, saved))
}

/// The `EEGhostUnit` an integer handle names (its [`ee_sim::ids::GhostId`]'s `to_raw`), read by value (None when
/// it is gone).
pub fn ghost(g: u64) -> Option<ee_sim::units::obj_fields::GhostObj> {
    ee_sim::units::obj_fields::with_ghost(g, |o| *o)
}

/// An `EETown`'s record (`EeTownFields`).
pub fn town<'a>(t: P) -> &'a EeTownFields {
    &at_head_mut::<ee_sim::cp::town::EeCpTownObj>(t, 0).town
}

/// A live `EePhysicsObject` by address.
pub fn physics_obj<'a>(physics: P) -> &'a mut crate::physics::EePhysicsObject {
    at_head_mut(physics, 0)
}

/// The physics' saved block (`static_cast<EeUnitsPhysicsSaved*>(physics)`).
pub fn physics_saved<'a>(physics: P) -> &'a mut EeUnitsPhysicsSaved {
    &mut physics_obj(physics).saved
}

/// `gPhysics`' saved block.
pub fn g_physics_saved<'a>() -> &'a mut EeUnitsPhysicsSaved {
    physics_saved(super::globals::get!(gPhysics) as P)
}

/// `gPhysics`' `RTSPhysics` record.
pub fn g_physics_rts<'a>() -> &'a mut EeRtsPhysicsFields {
    physics_rts(super::globals::get!(gPhysics) as P)
}

/// A physics' `RTSPhysics` record.
pub fn physics_rts<'a>(physics: P) -> &'a mut EeRtsPhysicsFields {
    &mut physics_obj(physics).rts
}

/// Access the current HUD only for the duration of the field operation.
pub fn with_main_form<R>(
    f: impl FnOnce(&mut crate::screens::main_form_fields::EeScreensMainFormFields) -> R,
) -> Option<R> {
    crate::screens::main_form_fields::with_fields(crate::screens::ui_objects::main_game_form() as usize, f)
}

/// `gWorld.mLobbyOptions`' record (`gGameOptions`: the world's cast, one case).
pub fn lobby_options<'a>() -> &'a mut crate::app::game_options::EeAppOptionsFields {
    opt_mut(lobby_options_ptr())
}

/// `&gWorld.mLobbyOptions` (the `EEGameOptions` whose record [`lobby_options`] is).
pub fn lobby_options_ptr() -> P {
    g_world() + core::mem::offset_of!(super::global_objects::WorldM, mLobbyOptions)
}

/// A terrain type's record (`EETerrainTypeTable`'s only base, no vtable: the same address).
pub fn terrain_type<'a>(t: P) -> &'a mut ee_data::tables::EeDataTerrainTypeFields {
    at_head_mut(t, 0)
}

/// Snapshot the live map dimensions without lending a mutable record across callbacks.
pub fn world_map_rts() -> ee_sim::world::map_fields::EeUnitsRtsMapFields {
    *super::map::rts(super::map::world_map())
}

/// A terrain's record (`EETerrainTable`'s base: its cast, one case).
pub fn terrain<'a>(t: P) -> &'a mut ee_data::tables::EeDataTerrainFields {
    super::db_media::terrain_fields(t)
}

/// A unit class's upgrade table (`mImprovements`: its Rust record).
pub fn improvements<'a>(c: P) -> &'a ee_data::tables::EeDataUpgradeFields {
    at_head_mut(uc_links(c).mImprovements.as_ptr() as P, 0)
}

/// `gUserInterface`'s record (the UI object is live: the C++ read it through the global).
pub fn user_interface() -> std::sync::Arc<crate::screens::ui_objects::EeScreensUserInterfaceFields> {
    crate::screens::ui_objects::ui().expect("gUserInterface")
}

/// `gGamePreferences`' settings (`GetSettings()`).
pub fn settings<'a>() -> &'a mut crate::app::settings::EeAppSettingsFields {
    at_head_mut(super::global_objects::settings() as P, 0)
}

/// The world's `RTSWorld` record (`w`: `&gWorld`; ee_sim records.rs).
pub fn world_rts<'a>(w: P) -> &'a mut ee_sim::records::EeRtsWorldFields {
    at_head_mut(w, std::mem::offset_of!(super::global_objects::WorldM, rts))
}

/// The world's `EEWorld` record.
pub fn world<'a>(w: P) -> &'a mut ee_sim::records::EeWorldFields {
    at_head_mut(w, std::mem::offset_of!(super::global_objects::WorldM, fields))
}

/// `w->mPlayers[i]` (0 for an empty slot).
pub fn world_player(w: P, i: usize) -> P {
    world_rts(w).mPlayers[i] as P
}

/// `w->GetCurrentPlayer()`: `mPlayers[mCurrentPlayer]`.
pub fn world_current_player(w: P) -> P {
    world_player(w, world(w).mCurrentPlayer as usize)
}

/// A calamity's pointer members and effect handle (`EeCalamityLinks`, after its `EeCalamityFields`).
pub fn cal_links<'a>(c: P) -> &'a mut ee_sim::tech::calamity_record::EeCalamityLinks {
    at_head_mut(c, core::mem::offset_of!(CalamityHead, links))
}

// ---- round 18, fork C: `gWorld`'s records (direct `WorldM` access)

/// `gWorld.mUnits.mFirst`: the world's unit chain's first unit (0 for none).
pub use super::global_objects::world_units_first;

/// `&gWorld`.
pub fn g_world() -> P {
    super::global_objects::gWorld.as_mut_ptr() as P
}

/// `gWorld.mPlayers[i]` (0 for an empty slot).
pub fn g_player(i: usize) -> P {
    world_player(g_world(), i)
}

/// `gWorld`'s `RTSWorld` record ([`world_rts`]).
pub fn g_rts<'a>() -> &'a mut ee_sim::records::EeRtsWorldFields {
    world_rts(g_world())
}

/// `gWorld`'s `EEWorld` record ([`world`]).
pub fn g_fields<'a>() -> &'a mut ee_sim::records::EeWorldFields {
    world(g_world())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_records_are_the_object_plus_the_struct_offsets() {
        let o: P = 0x1000;
        // a unit's records are at `Unit`'s field offsets
        assert_eq!(un_rts(o) as P, 0x1000 + core::mem::offset_of!(Unit, rts));
        assert_eq!(un_fields(o) as P, 0x1000 + core::mem::offset_of!(Unit, unit));
        assert_eq!(cx_fields(o) as P, 0x1000 + core::mem::offset_of!(Unit, complex));
        assert_eq!(uc_fields(o) as P, 0x1000 + std::mem::offset_of!(ee_sim::world::UnitClass, fields));
        assert_eq!(pl_rts(o) as P, 0x1000 + std::mem::offset_of!(Player, rts));
        assert_eq!(pl_fields(o) as P, 0x1000 + std::mem::offset_of!(Player, fields));
        let mut cp_player = Player::new_computer();
        let cp_addr = &mut cp_player as *mut Player as P;
        let expected_cp = &mut cp_player.computer_mut().unwrap().fields as *mut _ as P;
        assert_eq!(core::ptr::from_mut(cp_fields_mut(cp_addr)) as P, expected_cp);
    }

    #[test]
    fn g_world_is_the_global_world_storage() {
        assert_eq!(g_world(), super::super::global_objects::gWorld.as_mut_ptr() as P);
        assert_eq!(std::mem::offset_of!(super::super::global_objects::WorldM, rts), 0);
        let mut rts = ee_sim::records::EeRtsWorldFields::default();
        world_rts(std::ptr::from_mut(&mut rts) as P).mNumPlayers = 5;
        assert_eq!(rts.mNumPlayers, 5);
    }
}

/// A doppelganger's getters over its records (units round 20: were the graphics, minimap and tile hosts'
/// `RoDoppel*`, `MmDopp*`, `TlImage*` and `FxDoppelgangerIsBuilt` cases, ee/EEComplexDoppelganger.h's inline
/// bodies): each reads the doppelganger `d` in the world's arena and answers a value (a gone one reads as empty).
pub mod dop {
    use super::P;
    use ee_base::math::types::GeTransformation;
    use ee_sim::ids::DoppelgangerId;
    use ee_sim::units::obj_fields::{DoppelgangerObj, EeUnitsComplexDopFields, EeUnitsDopFields};

    fn read<R>(d: DoppelgangerId, f: impl FnOnce(&DoppelgangerObj) -> R) -> Option<R> {
        ee_sim::units::obj_fields::with_doppelganger(d.to_raw(), f)
    }

    fn fields<R: Default>(d: DoppelgangerId, f: impl FnOnce(&EeUnitsDopFields) -> R) -> R {
        read(d, |o| f(&o.base)).unwrap_or_default()
    }

    /// The complex doppelganger's record (`GetComplexDoppelganger()`), None for a simple one.
    fn complex(d: DoppelgangerId) -> Option<EeUnitsComplexDopFields> {
        read(d, |o| o.base.mIsComplex.then_some(o.complex)).flatten()
    }

    /// `mUnit`
    pub fn unit(d: DoppelgangerId) -> P {
        fields(d, |f| f.mUnit.raw())
    }

    /// `mPlayer` (the viewing player)
    pub fn viewer(d: DoppelgangerId) -> P {
        fields(d, |f| f.mPlayer.raw())
    }

    /// `mTile`
    pub fn tile(d: DoppelgangerId) -> P {
        read(d, |o| o.base).map_or(0, |base| base.tile_handle()) as P
    }

    /// `IsComplex()`
    pub fn is_complex(d: DoppelgangerId) -> bool {
        fields(d, |f| f.mIsComplex)
    }

    /// `GetAnimation()`
    pub fn animation(d: DoppelgangerId) -> i32 {
        complex(d).map_or(0, |c| c.mAnimation as i32)
    }

    /// `GetFrame()`
    pub fn frame(d: DoppelgangerId) -> i32 {
        complex(d).map_or(0, |c| c.mFrame as i32)
    }

    /// `GetHitPoints()` (-1: a simple one)
    pub fn hit_points(d: DoppelgangerId) -> i32 {
        complex(d).map_or(-1, |c| c.mPackedHitPoints & 0x7fff_ffff)
    }

    /// `IsBuilt()` (a simple one counts as built)
    pub fn is_built(d: DoppelgangerId) -> bool {
        complex(d).is_none_or(|c| (c.mPackedHitPoints as u32) & 0x8000_0000 != 0)
    }

    /// `IsFoundation()`
    pub fn is_foundation(d: DoppelgangerId) -> bool {
        complex(d).is_some_and(|c| c.mIsFoundation)
    }

    /// `GetTransformation(out)`: a complex one's (a simple one leaves `out`)
    pub fn transformation(d: DoppelgangerId, out: &mut GeTransformation) {
        if let Some(c) = complex(d) {
            *out = c.mTransformation;
        }
    }

    /// `GetIsValid()`: the unit's `mIsValid`
    pub fn is_valid(d: DoppelgangerId) -> bool {
        super::with_unit(unit(d), |u| u.rts.mIsValid)
    }

    /// `GetPlayer()`: the unit's owner
    pub fn player(d: DoppelgangerId) -> P {
        super::unit_player(unit(d))
    }

    /// The owner's upgrade of the unit's class (`GetPlayer()->GetUpgrade(type)`)
    pub fn upgrade(d: DoppelgangerId) -> P {
        let (player, kind) = super::owner_and_type(unit(d)).expect("live image class");
        super::player_upgrade(player, kind)
    }

    /// `GetModel()`: a complex one's, else the owner's model of the unit's class
    pub fn model(d: DoppelgangerId) -> P {
        complex(d).map_or_else(|| super::stats_links(upgrade(d)).mModel.raw(), |c| c.mModel.raw())
    }

    /// `GetScale()`: a complex one's, else the unit class's
    pub fn scale(d: DoppelgangerId) -> f32 {
        complex(d).map_or_else(
            || super::try_with_unit_class(unit(d), |class| class.fields.mScale).expect("live image class"),
            |c| c.mScale,
        )
    }
}
