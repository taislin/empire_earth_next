//! Typed, read-only views of the C++ world's objects, read in place through the registered layout (layout.rs):
//! [`UnitView`], [`ClassView`], [`StatsView`], [`PlayerView`], [`MapView`], [`TileView`] and [`WorldView`].
//!
//! The rules (docs/progress/world-views.md):
//! - A view borrows a [`RecordRead`] or [`WorldRead`] token and cannot outlive it. A token says that no other thread writes the
//!   objects while it lives: the simulation thread inside a call from C++, or a holder of the world's lock. The
//!   token stays on its originating thread, with one end point at drop.
//! - A view is made only from a handle passed in by C++ (`of`, requiring that the handle be a live object of the
//!   view's class) or from a store lookup ([`UnitView::of`]), and from other views' pointer members.
//! - A view never touches a reference count, holds no Rust reference into the object (each read is a copy of
//!   the member's bytes), and is never kept across ticks.
//! - Save readers normalize flag bytes when constructing records. The views read typed `bool` fields.
//! - Debug builds check a unit's object-kind byte (`RTSUnit::mObjectKind`) when the view is made, and that an
//!   `EEUnit` or `EEComplexUnit` member is read only from an object of that class.

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::world::unit::UnitKey;
use std::marker::PhantomData;

use crate::app::options_fields::EeAppOptionsFields;
use crate::records::{EeRtsWorldFields, EeWorldFields};
use crate::units::physics_save::{EeUnitsPhysicsSaved, SessionClock};
use crate::units::player_lists::PlayerList;
use crate::units::player_objects::EeUnitsPlayerObjects;
use crate::world::map_fields::{EeUnitsMapFields, EeUnitsRtsMapFields};
use crate::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use crate::world::unit_class_fields::EeUnitsUnitClassFields;
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

// `RTSUnit::mObjectKind`'s values: an `EEUnit`, an `EEComplexUnit` (0: an `RTSUnit`).
use crate::units::kinds::{EE_OBJECT_COMPLEX_UNIT as OBJECT_COMPLEX_UNIT, EE_OBJECT_UNIT as OBJECT_UNIT};
/// The world's player slots (`RTSWorld::mPlayers`).
pub const EE_WORLD_PLAYER_SLOTS: usize = 17;

/// A thread-bound read token borrowed by every view. No separate end operation
/// exists, so a caller cannot accidentally end another live token.
///
/// ```compile_fail,E0277
/// fn move_read(token: ee_sim::world::WorldRead) {
///     std::thread::spawn(move || drop(token));
/// }
/// ```
///
/// ```compile_fail,E0382
/// fn end_twice(token: ee_sim::world::WorldRead) {
///     drop(token);
///     drop(token);
/// }
/// ```
///
/// ```compile_fail,E0515
/// use ee_sim::world::{UnitView, WorldRead};
/// fn escape<'a>(token: WorldRead, unit: u64) -> Option<UnitView<'a>> {
///     UnitView::of(&token, unit)
/// }
/// ```
#[must_use = "hold this token while reading world views"]
pub struct WorldRead {
    publication: WorldPublication,
    handles: RecordRead,
}

impl std::ops::Deref for WorldRead {
    type Target = RecordRead;

    fn deref(&self) -> &RecordRead {
        &self.handles
    }
}

/// Lifetime and thread checks for live handle views. Queries on an existing
/// handle have no need to fetch the game's published RTS or lobby records.
/// The caller still owns simulation access for the duration of the scope.
#[must_use]
pub struct RecordRead {
    _thread: PhantomData<std::rc::Rc<()>>,
    #[cfg(debug_assertions)]
    owner: std::thread::ThreadId,
}

/// Stable game records captured from a read scope. A game owns the records
/// across resets and outlives the Lua states it creates. This retains their
/// identity only, never a player, tile, or a borrow of the arena.
#[derive(Clone)]
pub(crate) struct WorldPublication {
    records: Option<PublishedWorld>,
    _thread: PhantomData<std::rc::Rc<()>>,
}

impl RecordRead {
    fn new() -> Self {
        Self {
            _thread: PhantomData,
            #[cfg(debug_assertions)]
            owner: std::thread::current().id(),
        }
    }

    pub(crate) fn scope<R>(read: impl FnOnce(&Self) -> R) -> R {
        read(&Self::new())
    }
}

impl WorldPublication {
    pub(crate) fn for_player(player: Option<PlayerView<'_>>) -> Self {
        let records = player.and_then(|p| p.player().published_rts.clone());
        Self { records, _thread: PhantomData }
    }

    pub(crate) fn from_world(world: &crate::World) -> Self {
        Self { records: world.published_rts.clone(), _thread: PhantomData }
    }

    /// The caller must already own simulation access, as for WorldRead::from_publication.
    pub(crate) fn read(self) -> WorldRead {
        WorldRead { publication: self, handles: RecordRead::new() }
    }
}

/// Published player slots can differ from installed players while loading.
#[derive(Clone, Copy)]
pub enum PlayerSlots {
    Published,
    Installed,
    /// All arena slots, even before a matching RTS roster is published.
    AllInstalled,
}

/// A diagnostic projection of ordered player chains. Copy the needed data
/// here and run model access, game callbacks or save operations afterwards.
pub trait PlayerUnitScan {
    /// Return false to stop before the first player, e.g. on a missing map.
    /// An all-installed scan can run before the RTS world is published.
    fn begin(&mut self, _arena: &crate::World, _published: Option<&WorldView<'_>>) -> bool {
        true
    }

    fn player<'a>(&mut self, world: &'a crate::World, slot: usize, units: impl Iterator<Item = UnitView<'a>>);
}

impl PlayerSlots {
    pub(super) fn scan_in<'a>(
        self,
        arena: &'a crate::World,
        published: Option<&WorldView<'a>>,
        first: usize,
        scan: &mut impl PlayerUnitScan,
    ) -> bool {
        let end = match (self, published) {
            (Self::AllInstalled, _) => EE_WORLD_PLAYER_SLOTS,
            (_, Some(world)) => world.num_players() as usize,
            (_, None) => return false,
        };
        if !scan.begin(arena, published) {
            return false;
        }
        for slot in first..end {
            let player = match self {
                Self::Published => published.and_then(|p| p.player(slot)),
                Self::Installed | Self::AllInstalled => {
                    crate::ids::PlayerId::from_index(slot).and_then(|id| PlayerView::from_world(arena, id))
                }
            };
            if let Some(player) = player {
                scan.player(arena, slot, player.units_in(arena));
            }
        }
        true
    }
}

impl RecordRead {
    /// Visit nonempty slots in RTS order under one arena borrow. A game's
    /// neutral player occupies slot zero. Do not renumber holes or skip
    /// empty unit chains, which delimit players in capture output.
    pub fn scan_player_units(&self, slots: PlayerSlots, first: usize, scan: &mut impl PlayerUnitScan) -> bool {
        self.inspect(|arena| {
            let world = WorldView::from_world(arena);
            Some(slots.scan_in(arena, world.as_ref(), first, scan))
        })
        .unwrap_or(false)
    }

    /// Resolve a retained unit for one read. A generation is usable only
    /// if it still identifies the supplied handle. Some effects only keep
    /// an address, and an unattached effect can still read other endpoints.
    pub fn project_retained_unit<R>(
        &self,
        handle: u64,
        id: Option<crate::ids::UnitId>,
        project: impl FnOnce(&crate::World, Option<UnitView<'_>>) -> R,
    ) -> R {
        self.inspect(|world| Some(project(world, UnitView::retained_in(world, handle, id))))
            .expect("a registered world for the effect")
    }

    /// Token-backed unit views must validate each link in the live arena.
    pub(crate) fn inspect<R>(&self, read: impl FnOnce(&crate::World) -> Option<R>) -> Option<R> {
        crate::world::game_hooks::try_with_world(read)?
    }
}

impl WorldRead {
    /// The RTS record associated with this read, if the game registered one.
    pub fn view(&self) -> Option<WorldView<'_>> {
        self.publication.records.as_ref().map(WorldView::at)
    }

    pub(crate) fn publication(&self) -> WorldPublication {
        self.publication.clone()
    }

    /// Opens a read of the world. It takes no lock: a token is the caller's statement that it holds the world
    /// (`gWorld.mLock` for read or write, or the simulation thread's ownership), never a lock taken here. A thread
    /// that already holds the world lock for write (the editor's actions, the tab switch) must not take a read on
    /// top of it (EeTsLock deadlocks), and some readers hold no lock at all (the editor's construction thread, the
    /// main menu, the lobby, where no game runs).
    ///
    /// # Safety
    /// No other thread writes the world's objects while the token lives: the caller runs on the simulation thread
    /// inside a call from C++ (which holds the world), or holds the world's lock. A call back into C++ while views
    /// live is allowed (views hold no references), but a view must not be used to read an object such a call
    /// freed.
    pub fn from_publication(records: &PublishedWorld) -> WorldRead {
        WorldPublication { records: Some(records.clone()), _thread: PhantomData }.read()
    }

    /// A token for owned handles without a published RTS or lobby.
    pub fn unpublished() -> WorldRead {
        WorldPublication { records: None, _thread: PhantomData }.read()
    }
}

#[test]
fn publication_keeps_its_world_identity_and_reads_live_fields_on_each_callback() {
    use super::view_tests::FakeWorld;
    let mut first = Box::new(FakeWorld::default());
    let mut second = Box::new(FakeWorld::default());
    first.rts.mNumPlayers = 3;
    second.rts.mNumPlayers = 7;
    let publish = |game: &FakeWorld| {
        WorldPublication { records: Some(WorldView::fixture(game).fixture_records()), _thread: PhantomData }
            .read()
            .publication()
    };
    let owner = publish(&first);
    let other = publish(&second);
    let count = |input: WorldPublication| input.read().view().unwrap().num_players();
    assert_eq!(count(owner.clone()), 3);
    assert_eq!(count(other.clone()), 7);
    first.rts.mNumPlayers = 5;
    assert_eq!(count(owner), 5);
    assert_eq!(count(other), 7);
}

#[test]
fn retained_views_follow_only_their_own_live_physics_clock() {
    let first = super::view_tests::FakeWorld::default();
    let other = super::view_tests::FakeWorld::default();
    let mut owner = crate::World::new();
    let records = WorldView::fixture(&first).fixture_records();
    let clock = records.clock.clone();
    owner.published_rts = Some(records);
    let publication = WorldPublication::from_world(&owner);
    let token = publication.clone().read();
    let view = token.view().unwrap();
    clock.update(|s| s.mGameTime = 35);
    assert!(view.physics().is_none());
    assert_eq!(view.game_time(), 0);
    clock.publish();
    assert_eq!(view.game_time(), 35);
    view.set_time_of_day_running(true);
    assert!(clock.saved().mTimeOfDayRuns);
    let other = WorldView::fixture(&other).fixture_records();
    other.clock.update(|s| s.mGameTime = 17);
    other.clock.publish();
    owner.published_rts = Some(other);
    clock.update(|s| {
        s.mGameTime = 89;
        s.mTickTimeMs = 12;
    });
    assert_eq!(view.tick_ms(), 12);
    assert_eq!(publication.read().view().unwrap().game_time(), 89);
    clock.retire();
    assert!(view.physics().is_none());
    assert_eq!(WorldView::from_world(&owner).unwrap().game_time(), 17);
}

impl Drop for RecordRead {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        debug_assert_eq!(self.owner, std::thread::current().id(), "read token ended on another thread");
    }
}

/// One of the Rust records inside a viewed object (the record types of this module's siblings), read member by
/// member with [`Record::get`]; never a raw offset calculation.
pub struct Record<'t, T> {
    p: *const T,
    _t: PhantomData<&'t RecordRead>,
}

impl<T> Clone for Record<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Record<'_, T> {}

impl<'t, T> Record<'t, T> {
    fn at(object: usize, offset: u64) -> Self {
        Record { p: std::ptr::with_exposed_provenance(object + offset as usize), _t: PhantomData }
    }
    /// A record directly from a live reference.
    pub(crate) fn from_ref(r: &'t T) -> Self {
        Record { p: r, _t: PhantomData }
    }
    /// The record's raw address.
    pub fn ptr(&self) -> *const T {
        self.p
    }
    /// Direct shared reference to the underlying record for `'t`.
    pub fn get(&self) -> &'t T {
        // SAFETY: a view's record is a live object's while its token lives (the view's contract)
        unsafe { &*self.p }
    }
}

// ---- the views (partitioned by Phase 3 family ownership: WP-A..E)

// ============================================================================
// WP-E: Units (`UnitView`)
// ============================================================================

/// A unit object (`RTSUnit`, `EEUnit` or `EEComplexUnit`) of `ee_sim::world::unit::Units`
/// (`Arena<UnitId, UnitEntry>`): every view is made from an arena lookup.
#[derive(Clone, Copy)]
pub struct UnitView<'t> {
    object: usize,
    unit_id: crate::ids::UnitId,
    kind: u8,
    source: UnitSource<'t>,
}

// A read token may outlive a single arena borrow. A view made directly from
// a World instead keeps that exact owner for all subsequent links.
#[derive(Clone, Copy)]
enum UnitSource<'t> {
    Arena(&'t crate::World),
    Token(&'t RecordRead),
}

impl<'t> UnitSource<'t> {
    fn resolve<R>(self, read: impl FnOnce(&crate::World) -> Option<R>) -> Option<R> {
        match self {
            Self::Arena(world) => read(world),
            Self::Token(token) => token.inspect(read),
        }
    }

    fn lookup(self, world: &crate::World, key: UnitKey) -> Option<UnitView<'t>> {
        if let Self::Arena(owner) = self {
            if !std::ptr::eq(owner, world) {
                return None;
            }
        }
        let (id, u) = key.resolve(world)?;
        let kind = u.rts.mObjectKind.mValue;
        debug_assert!(kind <= OBJECT_COMPLEX_UNIT, "ee_sim::world: {id:?} is not a unit (kind byte {kind})");
        Some(UnitView { object: u.as_handle() as usize, unit_id: id, kind, source: self })
    }
}

impl<'t> UnitView<'t> {
    /// Safe view of a live or dying unit in `world`'s `Units` arena by its generational [`crate::ids::UnitId`],
    /// borrowing `world` directly without a [`WorldRead`] token.
    pub fn from_world_id(world: &'t crate::World, id: crate::ids::UnitId) -> Option<UnitView<'t>> {
        UnitSource::Arena(world).lookup(world, UnitKey::Id(id))
    }

    /// Safe view of a live or dying unit in `world`'s `Units` arena by its handle (`None` for 0 or unknown),
    /// borrowing `world` directly without a [`WorldRead`] token.
    pub fn from_world_handle(world: &'t crate::World, handle: u64) -> Option<UnitView<'t>> {
        Self::from_world_id(world, world.units().id_of_handle(handle)?)
    }

    /// A retained address may have a generation from the original
    /// attachment or only a live handle after a repair.
    pub fn retained_in(world: &'t crate::World, handle: u64, id: Option<crate::ids::UnitId>) -> Option<Self> {
        if handle == 0 {
            return None;
        }
        id.and_then(|id| Self::from_world_id(world, id))
            .filter(|u| u.handle() == handle)
            .or_else(|| Self::from_world_handle(world, handle))
    }

    /// Safe view of a unit by its serialized [`crate::ids::SavedUnitId`] in `world`'s `Units` arena,
    /// borrowing `world` directly without a [`WorldRead`] token.
    pub fn from_world_saved_id(world: &'t crate::World, id: u32) -> Option<UnitView<'t>> {
        let uid = world.units().id_by_saved(crate::ids::SavedUnitId::new(id))?;
        Self::from_world_id(world, uid)
    }

    /// Safe view of a live or dying unit in `world`'s `Units` arena by its generational [`crate::ids::UnitId`].
    pub fn of_id_in(token: &'t RecordRead, world: &crate::World, id: crate::ids::UnitId) -> Option<UnitView<'t>> {
        UnitSource::Token(token).lookup(world, UnitKey::Id(id))
    }

    /// Safe view of a live or dying unit in `world`'s `Units` arena by its raw handle (None for 0 or unknown).
    pub fn of_handle_in(token: &'t RecordRead, world: &crate::World, handle: u64) -> Option<UnitView<'t>> {
        UnitSource::Token(token).lookup(world, UnitKey::Handle(handle))
    }

    /// Validate a handle, a retained generation, or a saved ID against the current arena.
    /// Only saved IDs also consult the legacy store.
    pub fn of(token: &'t RecordRead, key: impl Into<UnitKey>) -> Option<Self> {
        let key = key.into();
        if matches!(key, UnitKey::Handle(0) | UnitKey::ComplexOf(0)) {
            return None;
        }
        token.inspect(|world| UnitSource::Token(token).lookup(world, key))
    }

    /// The unit of serialized id `id` (`SavedUnitId`) in `world`'s `Units` arena.
    pub fn by_id_in(token: &'t RecordRead, world: &crate::World, id: u32) -> Option<UnitView<'t>> {
        let uid = world.units().id_by_saved(crate::ids::SavedUnitId::new(id))?;
        Self::of_id_in(token, world, uid)
    }

    /// `mComplexUnit` resolved against `world` without re-entering the global world lock.
    pub fn complex_unit_in(&self, world: &crate::World) -> Option<UnitView<'t>> {
        let id = self.unit_fields().mComplexUnit?;
        self.source.lookup(world, UnitKey::Id(id))
    }

    /// Returns the generational [`crate::ids::UnitId`] of this unit.
    pub fn unit_id(&self) -> Option<crate::ids::UnitId> {
        Some(self.unit_id)
    }

    /// Returns the H6 lifecycle state (`Live` or `Dying`) of this unit in `world`.
    pub fn life_in(&self, world: &crate::World) -> Option<crate::world::unit::UnitLife> {
        world.units().life(self.unit_id)
    }

    #[inline]
    fn unit_ref(&self) -> &'t crate::world::unit::Unit {
        Record::<'t, crate::world::unit::Unit>::at(self.object, 0).get()
    }

    fn need_unit(&self) {
        debug_assert!(self.kind >= OBJECT_UNIT, "ee_sim::world: an EEUnit member of an RTSUnit {:#x}", self.object);
    }

    fn need_complex(&self) {
        debug_assert!(
            self.kind == OBJECT_COMPLEX_UNIT,
            "ee_sim::world: an EEComplexUnit member of a kind {} unit {:#x}",
            self.kind,
            self.object
        );
    }

    /// The unit's handle (its `RTSUnit*`'s address).
    pub fn handle(&self) -> u64 {
        self.object as u64
    }
    /// `mObjectKind` (ee_sim::units::kinds' `EE_OBJECT_*`: 0 an `RTSUnit`, 1 an `EEUnit`, 2 an `EEComplexUnit`).
    pub fn kind(&self) -> u8 {
        self.kind
    }
    /// An `EEUnit` (or an `EEComplexUnit`).
    pub fn is_unit(&self) -> bool {
        self.kind >= OBJECT_UNIT
    }
    pub fn is_complex(&self) -> bool {
        self.kind == OBJECT_COMPLEX_UNIT
    }

    // -- the records
    /// `RTSUnit`'s record (`EeUnitsRtsUnitFields`).
    pub fn rts(&self) -> Record<'t, EeUnitsRtsUnitFields> {
        Record::from_ref(&self.unit_ref().rts)
    }
    /// Direct shared reference to `RTSUnit`'s record (`EeUnitsRtsUnitFields`).
    pub fn rts_fields(&self) -> &'t EeUnitsRtsUnitFields {
        &self.unit_ref().rts
    }
    /// `EEUnit`'s record (`EeUnitsUnitFields`): an `EEUnit`'s only.
    pub fn fields(&self) -> Record<'t, EeUnitsUnitFields> {
        self.need_unit();
        Record::from_ref(&self.unit_ref().unit)
    }
    /// Direct shared reference to `EEUnit`'s record (`EeUnitsUnitFields`).
    pub fn unit_fields(&self) -> &'t EeUnitsUnitFields {
        self.need_unit();
        &self.unit_ref().unit
    }
    /// `EEComplexUnit`'s record (`EeUnitsComplexUnitFields`): an `EEComplexUnit`'s only.
    pub fn complex(&self) -> Record<'t, EeUnitsComplexUnitFields> {
        self.need_complex();
        Record::from_ref(&self.unit_ref().complex)
    }

    // -- RTSUnit
    /// `mUnitID` (0xffffffff: none; the owner in its top byte)
    pub fn id(&self) -> u32 {
        self.rts_fields().mUnitID
    }
    /// `mTileX`, `mTileY` (-10000: off the map)
    pub fn tile_xy(&self) -> (i64, i64) {
        let rts = self.rts_fields();
        (rts.mTileX as i64, rts.mTileY as i64)
    }
    pub fn valid(&self) -> bool {
        self.rts_fields().mIsValid
    }
    pub fn queued_for_delete(&self) -> bool {
        self.rts_fields().mIsQueuedForDelete
    }
    pub fn node_freed(&self) -> bool {
        self.rts_fields().mIsNodeFreed
    }
    /// `mNext`'s [`crate::ids::UnitId`]
    pub fn next_id(&self) -> Option<crate::ids::UnitId> {
        self.rts_fields().mNext
    }
    /// `mNext`: the next unit of its owner's list
    pub fn next(&self) -> Option<UnitView<'t>> {
        self.view_of_id(self.rts_fields().mNext)
    }
    /// `mNext` resolved against `world` without re-entering the global world lock.
    pub fn next_in(&self, world: &crate::World) -> Option<UnitView<'t>> {
        let id = self.rts_fields().mNext?;
        self.source.lookup(world, UnitKey::Id(id))
    }
    /// `mTile`'s [`crate::ids::TilePos`] (`None` off the map)
    pub fn tile_pos(&self) -> Option<crate::ids::TilePos> {
        self.rts_fields().mTile
    }
    /// `mTile` resolved against `world` without re-entering the global world lock (`None` off the map).
    pub fn tile_in(&self, world: &crate::World) -> Option<TileView<'t>> {
        let pos = self.rts_fields().mTile?;
        TileView::at(world.map()?.tile_at_pos(pos)?.as_handle() as usize)
    }
    /// `mTile` (None off the map)
    pub fn tile(&self) -> Option<TileView<'t>> {
        self.tile_pos()?;
        self.source.resolve(|world| self.tile_in(world))
    }
    /// `mPlayer`'s [`crate::ids::PlayerId`]
    pub fn player_id(&self) -> Option<crate::ids::PlayerId> {
        self.rts_fields().mPlayer
    }
    /// `mPlayer` resolved against `world` without re-entering the global world lock.
    pub fn player_in(&self, world: &crate::World) -> Option<PlayerView<'t>> {
        let pid = self.rts_fields().mPlayer?;
        PlayerView::at(world.player_handle(pid) as usize)
    }
    /// `mPlayer` (its owner)
    pub fn player(&self) -> Option<PlayerView<'t>> {
        self.player_id()?;
        self.source.resolve(|world| self.player_in(world))
    }
    /// `mTileNode != NULL` (0: not a valid target)
    pub fn has_tile_node(&self) -> bool {
        self.rts_fields().mTileNode.is_some()
    }

    // -- EEUnit
    /// `mHitPoints` (> 0: alive)
    pub fn hit_points(&self) -> i64 {
        self.unit_fields().mHitPoints as i64
    }
    pub fn resource_amount(&self) -> i64 {
        self.unit_fields().mResourceAmount as i64
    }
    pub fn resource_type(&self) -> u64 {
        self.unit_fields().mResourceType as u64
    }
    pub fn hidden_flags(&self) -> u8 {
        self.need_unit();
        self.unit_ref().hidden_flags.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_hidden_flags(&self, flags: u8) {
        self.need_unit();
        self.unit_ref().hidden_flags.store(flags, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn or_hidden_flags(&self, bits: u8) {
        self.need_unit();
        self.unit_ref().hidden_flags.fetch_or(bits, std::sync::atomic::Ordering::Relaxed);
    }
    /// `mUnitClass`'s [`crate::ids::ClassId`]
    pub fn class_id(&self) -> Option<crate::ids::ClassId> {
        self.unit_fields().mUnitClass
    }
    /// `mUnitClass` resolved against `world`.
    pub fn class_in(&self, world: &crate::World) -> Option<ClassView<'t>> {
        let cid = self.unit_fields().mUnitClass?;
        ClassView::at(world.class(cid)?.as_handle() as usize)
    }
    /// `mUnitClass`
    pub fn class(&self) -> Option<ClassView<'t>> {
        self.class_id()?;
        self.source.resolve(|world| self.class_in(world))
    }
    /// `mStats` (its player's upgrade of its class)
    pub fn stats(&self) -> Option<StatsView<'t>> {
        StatsView::at(crate::ids::StatsHandle::opt_raw(self.unit_fields().mStats))
    }
    /// `mComplexUnit`'s [`crate::ids::UnitId`] (`None`: not a complex unit)
    pub fn complex_unit_id(&self) -> Option<crate::ids::UnitId> {
        self.unit_fields().mComplexUnit
    }
    /// `mComplexUnit`'s handle resolved against `world` without re-entering the global world lock (0: none).
    pub fn complex_unit_handle_in(&self, world: &crate::World) -> u64 {
        match self.unit_fields().mComplexUnit {
            None => 0,
            Some(id) if self.unit_id == id => self.object as u64,
            Some(id) => world.units().handle_of(id).unwrap_or(0),
        }
    }
    /// `mComplexUnit`'s handle (0: none; the unit itself for every complex unit on the map)
    pub fn complex_unit_handle(&self) -> u64 {
        match self.unit_fields().mComplexUnit {
            None => 0,
            Some(id) if self.unit_id == id => self.object as u64,
            Some(id) => self.handle_of_opt(Some(id)),
        }
    }
    /// `mComplexUnit`
    pub fn complex_unit(&self) -> Option<UnitView<'t>> {
        match self.unit_fields().mComplexUnit {
            None => None,
            Some(id) if self.unit_id == id => Some(*self),
            Some(id) => self.view_of_id(Some(id)),
        }
    }

    // -- EEComplexUnit
    pub fn height(&self) -> f32 {
        self.complex_fields().mHeight
    }
    pub fn sight(&self) -> f32 {
        self.complex_fields().mSight
    }
    pub fn facing(&self) -> u64 {
        self.complex_fields().mFacing as u64
    }
    pub fn is_built(&self) -> bool {
        self.complex_fields().mIsBuilt
    }
    pub fn commandable(&self) -> bool {
        self.complex_fields().mIsCommandable
    }
    pub fn cloaked(&self) -> bool {
        self.complex_fields().mIsCloaked
    }
    pub fn cloakable(&self) -> bool {
        self.complex_fields().mIsCloakable
    }
    pub fn experience(&self) -> u16 {
        self.complex_fields().mExperience
    }
    pub fn formation_slot(&self) -> u64 {
        self.complex_fields().mFormationSlot as u64
    }
    pub fn power(&self) -> i64 {
        self.complex_fields().mPower as i64
    }
    /// `mPhysicalModel.GetLocation()` resolved against `world`.
    pub fn transform_in(&self, world: &crate::World) -> [[f32; 4]; 4] {
        self.need_complex();
        if let Some(u) = world.units().get(self.unit_id) {
            return u.physical_model.location.m;
        }
        self.unit_ref().physical_model.location.m
    }
    /// `mPhysicalModel.GetLocation()`: the transformation's rows
    pub fn transform(&self) -> [[f32; 4]; 4] {
        self.need_complex();
        self.unit_ref().physical_model.location.m
    }
    /// The location's x, y, z resolved against `world`.
    pub fn location_in(&self, world: &crate::World) -> [f32; 3] {
        let m = self.transform_in(world);
        [m[0][3], m[1][3], m[2][3]]
    }
    /// The location's x, y, z (`GETransformation::GetX` etc.: the last column)
    pub fn location(&self) -> [f32; 3] {
        let m = self.transform();
        [m[0][3], m[1][3], m[2][3]]
    }
    /// `mCommand`'s handle (an `EEUnitAction*`, 0: none)
    pub fn command_handle(&self) -> u64 {
        crate::ids::ActionHandle::opt_u64(self.complex_fields().mCommand)
    }
    /// `mCommand ? mCommand->mType : 0`
    pub fn command_type(&self) -> u32 {
        match self.command_handle() as usize {
            0 => 0,
            action => Record::<'t, crate::units::script::Action>::at(action, 0).get().kind,
        }
    }
    /// Number of queued waypoints in the unit's movement path.
    pub(crate) fn waypoint_count(&self) -> usize {
        self.unit_ref().waypoints.as_deref().map_or(0, |path| path.len())
    }
    /// `mGoalState`'s [`crate::ids::GoalId`]
    pub fn goal_id(&self) -> Option<crate::ids::GoalId> {
        self.complex_fields().mGoalState
    }
    /// `mGoalState`'s handle (an `EEUnitGoal*`, 0: none)
    pub fn goal_handle(&self) -> u64 {
        self.complex_fields().mGoalState.map_or(0, crate::ids::GoalId::to_raw)
    }
    /// `mGoalState`'s `mKind` and `mID` (None: no goal)
    pub fn goal(&self) -> Option<(u8, u32)> {
        let goal = self.goal_handle() as usize;
        if goal == 0 {
            return None;
        }
        self.source.resolve(|world| goal_kind_id_in(world, goal))
    }
    /// `mGoalState`'s `mKind` and `mID` resolved against `world` (no re-entrant lock).
    pub fn goal_in(&self, world: &crate::World) -> Option<(u8, u32)> {
        goal_kind_id_in(world, self.goal_handle() as usize)
    }
    /// `mGoalQueues`' Rust queues in index order, resolved against `world`.
    pub fn goal_queues_in(&self, world: &crate::World) -> Vec<u64> {
        if !self.is_complex() {
            return Vec::new();
        }
        if let Some(u) = world.units().get(self.unit_id) {
            return u.goal_queues().iter().map(|&q| q as u64).collect();
        }
        self.unit_ref().goal_queues().iter().map(|&q| q as u64).collect()
    }
    /// `mGoalQueues`' Rust queues in index order; none for a unit that is not complex.
    pub fn goal_queues(&self) -> Vec<u64> {
        if !self.is_complex() {
            return Vec::new();
        }
        self.unit_ref().goal_queues().iter().map(|&q| q as u64).collect()
    }
    /// `mActiveGoal`'s [`crate::ids::GoalId`]
    pub fn active_goal_id(&self) -> Option<crate::ids::GoalId> {
        self.complex_fields().mActiveGoal
    }
    pub fn active_goal_handle(&self) -> u64 {
        self.complex_fields().mActiveGoal.map_or(0, crate::ids::GoalId::to_raw)
    }
    /// `mActiveGoal`'s `mKind` and `mID` (None: none)
    pub fn active_goal(&self) -> Option<(u8, u32)> {
        let goal = self.active_goal_handle() as usize;
        if goal == 0 {
            return None;
        }
        self.source.resolve(|world| goal_kind_id_in(world, goal))
    }
    /// `mActiveGoal`'s `mKind` and `mID` resolved against `world` (no re-entrant lock).
    pub fn active_goal_in(&self, world: &crate::World) -> Option<(u8, u32)> {
        goal_kind_id_in(world, self.active_goal_handle() as usize)
    }
    /// `mActiveGroup`'s [`crate::ids::GroupId`]
    pub fn active_group_id(&self) -> Option<crate::ids::GroupId> {
        self.complex_fields().mActiveGroup
    }
    /// `mActiveGroup`'s handle (an `EEActiveGroup*`, 0: none)
    pub fn active_group_handle(&self) -> u64 {
        self.complex_fields().mActiveGroup.map_or(0, crate::ids::GroupId::to_raw)
    }
    /// `mHerd`'s handle (an `EEHerd*`, 0: none)
    pub fn herd_handle(&self) -> u64 {
        crate::ids::HerdHandle::opt_u64(self.complex_fields().mHerd)
    }
    fn handle_of_opt(&self, id: Option<crate::ids::UnitId>) -> u64 {
        let Some(id) = id else { return 0 };
        self.source.resolve(|world| world.units().handle_of(id)).unwrap_or(0)
    }

    fn view_of_id(&self, id: Option<crate::ids::UnitId>) -> Option<Self> {
        let key = UnitKey::Id(id?);
        self.source.resolve(|world| self.source.lookup(world, key))
    }

    /// `mContainer`'s [`crate::ids::UnitId`]
    pub fn container_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mContainer
    }
    /// `mContainer`'s handle (0: none)
    pub fn container_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mContainer)
    }
    /// `mContainer` (an airport holding an aircraft, a transport its cargo)
    pub fn container(&self) -> Option<UnitView<'t>> {
        self.view_of_id(self.complex_fields().mContainer)
    }
    /// `mPreviousPart`'s [`crate::ids::UnitId`]
    pub fn previous_part_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mPreviousPart
    }
    /// `mPreviousPart`'s handle (0: none, the first part of a linked group or a single unit)
    pub fn previous_part_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mPreviousPart)
    }
    /// `mPreviousPart`
    pub fn previous_part(&self) -> Option<UnitView<'t>> {
        self.view_of_id(self.complex_fields().mPreviousPart)
    }
    /// `mNextPart`'s [`crate::ids::UnitId`]
    pub fn next_part_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mNextPart
    }
    /// `mNextPart`'s handle (0: none)
    pub fn next_part_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mNextPart)
    }
    /// `mCurrentResearch`
    pub fn current_research(&self) -> i64 {
        self.complex_fields().mCurrentResearch as i64
    }
    /// `GetBuildQueueSize()`
    pub fn build_queue_len(&self) -> usize {
        self.complex_fields().mBuildQueue.len()
    }
    /// `mBuildQueue[i].mTechnology` (None past the end)
    pub fn build_queue_technology(&self, i: usize) -> Option<i64> {
        self.complex_fields().mBuildQueue.get(i).map(|e| e.mTechnology as i64)
    }
    /// The complex unit's record (its containers: units round 18).
    pub fn complex_fields(&self) -> &'t EeUnitsComplexUnitFields {
        self.complex().get()
    }
    /// `mCargo.size()`
    pub fn cargo_len(&self) -> usize {
        self.complex_fields().mCargo.len()
    }
    /// `mCargo[i]`'s [`crate::ids::UnitId`] (`None` past the end or for a NULL entry).
    pub fn cargo_id(&self, i: usize) -> Option<crate::ids::UnitId> {
        self.complex_fields().mCargo.get(i).copied().flatten()
    }
    /// `mCargo[i]`'s handle (0 past the end or for a NULL entry)
    pub fn cargo_handle(&self, i: usize) -> u64 {
        self.handle_of_opt(self.cargo_id(i))
    }
    /// `mCargo[i]` resolved against `world` without re-entering the global world lock.
    pub fn cargo_in(&self, world: &'t crate::World, i: usize) -> Option<UnitView<'t>> {
        UnitView::from_world_id(world, self.cargo_id(i)?)
    }
    /// `mCargo[i]`
    pub fn cargo(&self, i: usize) -> Option<UnitView<'t>> {
        self.view_of_id(self.cargo_id(i))
    }
}

/// The members the units' saves read (the units' state lane, round 1: unit_save_views.rs).
impl<'t> UnitView<'t> {
    /// `mLauncherClass`'s [`crate::ids::ClassId`]
    pub fn launcher_class_id(&self) -> Option<crate::ids::ClassId> {
        self.complex_fields().mLauncherClass
    }
    pub fn patrol_group_id(&self) -> Option<crate::ids::PatrolGroupId> {
        self.complex_fields().mPatrolGroup
    }
    pub fn patrol_group_handle(&self) -> u64 {
        self.complex_fields().mPatrolGroup.map_or(0, crate::ids::PatrolGroupId::to_raw)
    }
    pub fn home_base_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mHomeBase
    }
    pub fn home_base_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mHomeBase)
    }
    pub fn gathered_resource_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mGatheredResource
    }
    pub fn gathered_resource_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mGatheredResource)
    }
    pub fn last_attacker_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mLastAttacker
    }
    pub fn last_attacker_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mLastAttacker)
    }
    pub fn owner_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mOwner
    }
    pub fn owner_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mOwner)
    }
    pub fn mine_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mMine
    }
    pub fn mine_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mMine)
    }
    pub fn holder_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mHolder
    }
    pub fn holder_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mHolder)
    }
    pub fn behavior_id(&self) -> Option<crate::ids::BehaviorId> {
        self.complex_fields().mBehavior
    }
    pub fn behavior_handle(&self) -> u64 {
        crate::world::unit_fields::behavior_handle(self.complex_fields().mBehavior)
    }
    pub fn last_resource_id(&self) -> Option<crate::ids::UnitId> {
        self.complex_fields().mLastResource
    }
    pub fn last_resource_handle(&self) -> u64 {
        self.handle_of_opt(self.complex_fields().mLastResource)
    }
    /// `mHeldUnits`' [`crate::ids::UnitId`]s
    pub fn held_unit_ids(&self) -> &[Option<crate::ids::UnitId>] {
        &self.complex_fields().mHeldUnits
    }
    /// `mUnitVariables` (`long`s)
    pub fn unit_variables(&self) -> Vec<i64> {
        self.complex_fields().mUnitVariables.iter().map(|&v| v as i64).collect()
    }
    /// `mBoundedPathTiles` (`U2DPoint<long>`s: x, y)
    pub fn bounded_path_tiles(&self) -> Vec<(i64, i64)> {
        self.complex_fields().mBoundedPathTiles.iter().map(|t| (t.mX as i64, t.mY as i64)).collect()
    }
    /// `mContacts.mCount` and the contact unit handles in H5 prepend order, resolved against `world`.
    pub fn contacts_in(&self, world: &crate::World) -> (u64, Vec<u64>) {
        self.need_complex();
        if let Some(u) = world.units().get(self.unit_id) {
            let list = u.contacts().to_vec();
            return (list.len() as u64, list);
        }
        (0, Vec::new())
    }
    /// `mContacts.mCount` and the contact unit handles in H5 prepend order (from `Unit::contacts`).
    pub fn contacts(&self) -> (u64, Vec<u64>) {
        self.need_complex();
        let list = self.unit_ref().contacts().to_vec();
        (list.len() as u64, list)
    }
    /// `mCollisionTile`'s x and y
    pub fn collision_tile(&self) -> (i64, i64) {
        let t = self.complex_fields().mCollisionTile;
        (t.mX as i64, t.mY as i64)
    }
    /// `mInitialContactLocation`'s x, y, z
    pub fn contact_location(&self) -> [f32; 3] {
        let p = self.complex_fields().mInitialContactLocation;
        [p.x, p.y, p.z]
    }
    /// `mPhysicalModel.GetScale()` resolved against `world`.
    pub fn model_scale_in(&self, world: &crate::World) -> f32 {
        self.need_complex();
        if let Some(u) = world.units().get(self.unit_id) {
            return u.physical_model.scale;
        }
        self.unit_ref().physical_model.scale
    }
    /// `mPhysicalModel.GetScale()`
    pub fn model_scale(&self) -> f32 {
        self.need_complex();
        self.unit_ref().physical_model.scale
    }
    /// `mPhysicalModel.GetFrame()` resolved against `world`.
    pub fn model_frame_in(&self, world: &crate::World) -> u64 {
        self.need_complex();
        if let Some(u) = world.units().get(self.unit_id) {
            return u.physical_model.frame as u64;
        }
        self.unit_ref().physical_model.frame as u64
    }
    /// `mPhysicalModel.GetFrame()`
    pub fn model_frame(&self) -> u64 {
        self.need_complex();
        self.unit_ref().physical_model.frame as u64
    }
    /// `mConversionEffect.mValue`
    pub fn conversion_effect(&self) -> u32 {
        self.complex_fields().mConversionEffect.mValue
    }
    /// `mHealEffect.mValue`
    pub fn heal_effect(&self) -> u32 {
        self.complex_fields().mHealEffect.mValue
    }
    /// `mBuildQueue[i]`'s `mTechnology` and `mFlag`, in order
    pub fn build_queue(&self) -> Vec<(i64, i64)> {
        self.complex_fields().mBuildQueue.iter().map(|e| (e.mTechnology as i64, e.mFlag as i64)).collect()
    }
}

/// A goal's `mKind` and `mID` resolved against `world` (None for 0).
fn goal_kind_id_in(world: &crate::World, goal: usize) -> Option<(u8, u32)> {
    if goal == 0 {
        return None;
    }
    Some(world.goals().kind_id(goal as u64))
}

// ============================================================================
// WP-A: Unit classes and stats (`ClassView`, `StatsView`)
// ============================================================================

/// A unit class (`EEUnitClass`).
#[derive(Clone, Copy)]
pub struct ClassView<'t> {
    object: usize,
    _t: PhantomData<&'t RecordRead>,
}

impl<'t> ClassView<'t> {
    fn at(object: usize) -> Option<Self> {
        (object != 0).then_some(ClassView { object, _t: PhantomData })
    }
    /// Safe view of a borrowed [`UnitClass`](crate::world::unit_class::UnitClass).
    pub fn from_class(cls: &'t crate::world::unit_class::UnitClass) -> Self {
        ClassView { object: cls.as_handle() as usize, _t: PhantomData }
    }
    /// Safe view of a unit class in `world` by its typed [`crate::ids::ClassId`].
    pub fn from_world(world: &'t crate::World, id: crate::ids::ClassId) -> Option<Self> {
        world.class(id).map(Self::from_class)
    }
    /// Safe view of a unit class in `world` by its handle (`None` for 0 or an unknown handle).
    pub fn from_world_handle(world: &'t crate::World, handle: u64) -> Option<Self> {
        world.unit_classes().by_handle(handle).map(Self::from_class)
    }
    /// The view of the class `handle` (an `EEUnitClass*`; None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        let _ = token;
        Self::at(handle as usize)
    }
    pub fn handle(&self) -> u64 {
        self.object as u64
    }
    /// The underlying [`UnitClass`](crate::world::unit_class::UnitClass).
    pub fn unit_class(&self) -> &'t crate::world::unit_class::UnitClass {
        Record::<'t, crate::world::unit_class::UnitClass>::at(self.object, 0).get()
    }
    /// The class's record (`EeUnitsUnitClassFields`).
    pub fn fields(&self) -> Record<'t, EeUnitsUnitClassFields> {
        Record::from_ref(&self.unit_class().fields)
    }
    /// The class's links record (`EeUnitsUnitClassLinks`).
    pub fn links(&self) -> &'t crate::world::unit_class_fields::EeUnitsUnitClassLinks {
        &self.unit_class().links
    }
    /// `GetEffects()[i]` (the class's i-th `EEGraphicEffect*`, i < 29; 0: none)
    pub fn effect_handle(&self, i: usize) -> u64 {
        self.unit_class().effect_handle(i)
    }
    pub fn category(&self) -> u64 {
        self.unit_class().fields.mCategory as u64
    }
    pub fn unit_type(&self) -> u64 {
        self.unit_class().fields.mUnitType as u64
    }
    pub fn family(&self) -> u64 {
        self.unit_class().fields.mFamily as u64
    }
    pub fn range(&self) -> f32 {
        self.unit_class().fields.mRange
    }
    pub fn technology(&self) -> i64 {
        self.unit_class().fields.mTechnology as i64
    }
    pub fn ai_kind(&self) -> u64 {
        self.unit_class().fields.mAIKind as u64
    }
    /// `IsLandBuilding()` (`mIsLandBuildingClass`)
    pub fn land_building(&self) -> bool {
        self.unit_class().fields.mIsLandBuildingClass
    }
    pub fn vital(&self) -> bool {
        self.unit_class().fields.mIsVital
    }
    pub fn inactive(&self) -> bool {
        self.unit_class().fields.mIsInactive
    }
    pub fn blocks_tile(&self) -> bool {
        self.unit_class().fields.mBlocksTile
    }
    pub fn wall(&self) -> bool {
        self.unit_class().fields.mIsWall
    }
    pub fn tree(&self) -> bool {
        self.unit_class().fields.mIsTree
    }
    /// `mTileSize` (tiles per side)
    pub fn tile_size(&self) -> i64 {
        self.unit_class().fields.mTileSize as i64
    }
    pub fn unload_range(&self) -> f32 {
        self.unit_class().fields.mUnloadRange
    }
    pub fn inner_collision_sphere(&self) -> f32 {
        self.unit_class().fields.mInnerCollisionSphere
    }
    pub fn domains(&self) -> u8 {
        self.unit_class().fields.mDomains
    }
}

/// A unit's stats (`EEUnitClassUpgrade`: its player's upgrade of its class).
#[derive(Clone, Copy)]
pub struct StatsView<'t> {
    object: usize,
    _t: PhantomData<&'t RecordRead>,
}

impl<'t> StatsView<'t> {
    fn at(object: usize) -> Option<Self> {
        (object != 0).then_some(StatsView { object, _t: PhantomData })
    }
    /// Safe view of a borrowed [`UnitClassUpgrade`](crate::world::unit_class_upgrade::UnitClassUpgrade).
    pub fn from_upgrade(upgrade: &'t crate::world::unit_class_upgrade::UnitClassUpgrade) -> Self {
        StatsView { object: std::ptr::from_ref(upgrade) as usize, _t: PhantomData }
    }
    /// Safe view of a unit-class upgrade in `world` by its handle (`None` for 0 or an unknown handle).
    pub fn from_world_handle(world: &'t crate::World, handle: u64) -> Option<Self> {
        world.upgrade(handle).map(Self::from_upgrade)
    }
    /// The view of the stats `handle` (an `EEUnitClassUpgrade*`; None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        let _ = token;
        Self::at(handle as usize)
    }
    pub fn handle(&self) -> u64 {
        self.object as u64
    }
    /// The underlying [`UnitClassUpgrade`](crate::world::unit_class_upgrade::UnitClassUpgrade).
    pub fn upgrade(&self) -> &'t crate::world::unit_class_upgrade::UnitClassUpgrade {
        Record::<'t, crate::world::unit_class_upgrade::UnitClassUpgrade>::at(self.object, 0).get()
    }
    /// The stats' record (`EeUnitsUnitClassUpgradeFields`).
    pub fn fields(&self) -> Record<'t, EeUnitsUnitClassUpgradeFields> {
        Record::from_ref(&self.upgrade().fields)
    }
    /// The stats' links record (`EeUnitsUnitClassUpgradeLinks`).
    pub fn links(&self) -> &'t crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks {
        &self.upgrade().links
    }
    pub fn range(&self) -> f32 {
        self.upgrade().fields.mRange
    }
    pub fn scale(&self) -> f32 {
        self.upgrade().fields.mScale
    }
    pub fn max_hit_points(&self) -> i64 {
        self.upgrade().fields.mMaxHitPoints as i64
    }
    pub fn power(&self) -> i64 {
        self.upgrade().fields.mPower as i64
    }
    /// `mButton`'s handle (an `EEButtonObject*`, 0: none)
    pub fn button_handle(&self) -> u64 {
        self.upgrade().button_handle()
    }
}

// ============================================================================
// WP-D: Goals and groups (`GroupView`)
// ============================================================================

/// A generation-checked group link. Resolve it against the token on every
/// access because selection callbacks can change membership or retire it.
#[derive(Clone, Copy)]
pub struct GroupView<'t> {
    handle: u64,
    token: &'t RecordRead,
}

impl<'t> GroupView<'t> {
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        (handle != 0).then_some(Self { handle, token })
    }
    pub fn handle(&self) -> u64 {
        self.handle
    }
    pub fn kind_flags(&self) -> i32 {
        self.token.inspect(|w| w.groups().get_raw(self.handle).map(|g| g.kind_flags)).unwrap_or(0)
    }
    pub fn unit_type_count(&self, unit_type: i32) -> i32 {
        self.token
            .inspect(|w| w.groups().get_raw(self.handle)?.type_counts.get(&i64::from(unit_type)).copied())
            .unwrap_or(0) as i32
    }
    /// `GetNumUnits()`
    pub fn len(&self) -> usize {
        self.token.inspect(|w| w.groups().get_raw(self.handle).map(|g| g.units.len())).unwrap_or(0)
    }
    /// `GetNumUnits() == 0`
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// `GetUnit(i)`'s handle (an `EEComplexUnit*`; 0 past the end, where the C++ read past it)
    pub fn unit_handle(&self, i: usize) -> u64 {
        self.token.inspect(|w| w.groups().get_raw(self.handle)?.units.get(i).copied()).unwrap_or(0)
    }
    /// `GetFirstUnit()`'s handle (0 when empty)
    pub fn first_unit_handle(&self) -> u64 {
        self.unit_handle(0)
    }
    /// `Contains(unit)` (`EEGroup`'s: the first equal pointer in `mUnits`)
    pub fn contains(&self, unit: u64) -> bool {
        self.token.inspect(|w| w.groups().get_raw(self.handle).map(|g| g.units.contains(&unit))).unwrap_or(false)
    }
}

// ============================================================================
// WP-B: Players and computer players (`PlayerView`)
// ============================================================================

/// A player (`Player`, stored in `World::players`).
#[derive(Clone, Copy)]
pub struct PlayerView<'t> {
    object: usize,
    pub(super) store: Option<&'t crate::tech::store::TechStore>,
    _t: PhantomData<&'t RecordRead>,
}

impl<'t> PlayerView<'t> {
    fn at(object: usize) -> Option<Self> {
        (object != 0).then_some(PlayerView { object, store: None, _t: PhantomData })
    }
    /// Safe view of a borrowed [`Player`](crate::world::player::Player).
    pub fn from_player(player: &'t crate::world::player::Player) -> Self {
        PlayerView { object: player.as_handle() as usize, store: None, _t: PhantomData }
    }
    fn from_world_player(world: &'t crate::World, player: &'t crate::world::player::Player) -> Self {
        PlayerView { object: player.as_handle() as usize, store: Some(world.tech()), _t: PhantomData }
    }
    /// Safe view of a player in `world` by its typed [`crate::ids::PlayerId`].
    pub fn from_world(world: &'t crate::World, id: crate::ids::PlayerId) -> Option<Self> {
        world.player(id).map(|player| Self::from_world_player(world, player))
    }
    /// Resolve a published slot while a save is being loaded. Prefer an installed
    /// player, then validate the staged handle against the world's live players.
    pub fn from_slot_in(world: &'t crate::World, id: crate::ids::PlayerId) -> Option<Self> {
        let player = world.player(id).or_else(|| world.player_by_handle(world.player_handle(id)))?;
        Some(Self::from_world_player(world, player))
    }
    /// Safe view of a player in `world` by its handle (`None` for 0 or an unknown handle).
    pub fn from_world_handle(world: &'t crate::World, handle: u64) -> Option<Self> {
        if handle == 0 {
            return None;
        }
        world.player_id_of_addr(handle as usize).and_then(|id| Self::from_world(world, id))
    }
    /// The view of the player `handle` (None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        let _ = token;
        Self::at(handle as usize)
    }
    pub fn handle(&self) -> u64 {
        self.object as u64
    }
    /// Direct shared reference to the underlying [`crate::world::player::Player`].
    pub fn player(&self) -> &'t crate::world::player::Player {
        Record::<'t, crate::world::player::Player>::at(self.object, 0).get()
    }
    /// `RTSPlayer`'s record (`EeUnitsRtsPlayerFields`)
    pub fn rts(&self) -> Record<'t, EeUnitsRtsPlayerFields> {
        Record::from_ref(&self.player().rts)
    }
    /// `EEPlayer`'s saved numbers (`EeUnitsPlayerSaved`)
    pub fn saved(&self) -> Record<'t, EeUnitsPlayerSaved> {
        Record::from_ref(&self.player().saved)
    }
    /// `EEPlayer`'s other plain members (`EeUnitsPlayerFields`)
    pub fn fields(&self) -> Record<'t, EeUnitsPlayerFields> {
        Record::from_ref(&self.player().fields)
    }
    /// `EEPlayer`'s pointer members (`EeUnitsPlayerObjects`)
    pub fn objects(&self) -> Record<'t, EeUnitsPlayerObjects> {
        Record::from_ref(&self.player().objects)
    }
    /// `mPlayerID` (the index into another player's `mEnemies`)
    pub fn id(&self) -> u32 {
        self.player().rts.mPlayerID as u32
    }
    /// `mSlot` (the lobby slot, 0xff none)
    pub fn slot(&self) -> u8 {
        self.player().rts.mSlot
    }
    pub fn sees_all(&self) -> bool {
        self.player().rts.mSeesAll
    }
    pub fn observer(&self) -> bool {
        self.player().rts.mObserverMode
    }
    /// `mColor`'s red, green, blue
    pub fn color(&self) -> [f32; 3] {
        let c = self.player().objects.mColor;
        [c.red, c.green, c.blue]
    }
    /// `mSelectedGroup`'s handle (an `EESelectedGroup*`, 0: none)
    pub fn selected_group_handle(&self) -> u64 {
        self.player().objects.mSelectedGroup.raw() as u64
    }
    /// `mSelectedGroup`
    pub fn selected_group(&self, token: &'t RecordRead) -> Option<GroupView<'t>> {
        GroupView::of(token, self.selected_group_handle())
    }
    /// `mViewedUnit`'s handle (an `RTSUnit*`, 0: none)
    pub fn viewed_unit_handle(&self) -> u64 {
        self.player().objects.mViewedUnit.raw() as u64
    }
    /// `mSelectedViewedUnit`'s handle (an `RTSUnit*`, 0: none)
    pub fn selected_viewed_unit_handle(&self) -> u64 {
        self.player().objects.mSelectedViewedUnit.raw() as u64
    }
    /// `mComputerPlayer != NULL`
    pub fn has_computer_player(&self) -> bool {
        self.computer_player_handle() != 0
    }
    /// `mComputerPlayer`'s handle (an `EEComputerPlayer*`, 0: a human player)
    pub fn computer_player_handle(&self) -> u64 {
        self.player().objects.mComputerPlayer.raw() as u64
    }
    /// `mActiveGroup`'s handle (an `EESelectedGroup*`)
    pub fn active_group_handle(&self) -> u64 {
        self.player().objects.mActiveGroup.raw() as u64
    }
    /// `mGroups[i]`'s handle (a hot-key `EEGroup*`; 0 past the 20)
    pub fn hot_key_group_handle(&self, i: usize) -> u64 {
        self.player().objects.mGroups.get(i).map_or(0, |&g| g.raw() as u64)
    }
    /// `mEnemies[player]` (non-zero: at war; 0 past the table)
    pub fn enemy(&self, player: usize) -> u64 {
        self.player().saved.mEnemies.get(player).map_or(0, |&v| v as u64)
    }
    /// `mFirstUnit` resolved against `world` without re-entering the global world lock.
    pub fn first_unit_in(&self, world: &'t crate::World) -> Option<UnitView<'t>> {
        UnitView::from_world_handle(world, self.player().objects.mFirstUnit.raw() as u64)
    }
    /// Its units in list order resolved against `world` without re-entering the global world lock.
    pub fn units_in(&self, world: &'t crate::World) -> impl Iterator<Item = UnitView<'t>> + 't {
        std::iter::successors(self.first_unit_in(world), UnitView::next)
    }
    /// `mSharedLOS` (the saved record's)
    pub fn shared_los(&self) -> bool {
        self.player().saved.mSharedLOS
    }
    /// `mSaveVisMap`
    pub fn save_vis_map(&self) -> bool {
        self.player().rts.mSaveVisMap
    }
    /// The player's Rust list `list` (`mLists`, ee_units player_lists.rs; empty without one)
    pub fn list(&self, list: PlayerList) -> &[u64] {
        self.player().lists.as_deref().map_or(&[], |lists| lists[list].as_slice())
    }
    fn list_at(&self, list: PlayerList, i: usize) -> u64 {
        self.list(list).get(i).copied().unwrap_or(0)
    }
    /// `mAllies.size()`, `mAllies[i]`'s handle (0 past the end)
    pub fn allies_len(&self) -> usize {
        self.list(PlayerList::Allies).len()
    }
    pub fn ally_handle(&self, i: usize) -> u64 {
        self.list_at(PlayerList::Allies, i)
    }
    /// `mSightSharers.size()`, `mSightSharers[i]`'s handle
    pub fn sight_sharers_len(&self) -> usize {
        self.list(PlayerList::SightSharers).len()
    }
    pub fn sight_sharer_handle(&self, i: usize) -> u64 {
        self.list_at(PlayerList::SightSharers, i)
    }
    /// `mPendingUnits.size()`, `mPendingUnits[i]`'s handle
    pub fn pending_units_len(&self) -> usize {
        self.list(PlayerList::Pending).len()
    }
    pub fn pending_unit_handle(&self, i: usize) -> u64 {
        self.list_at(PlayerList::Pending, i)
    }
    /// `mTowns`, `mHerds`: their sizes and entries' handles (`EETown*`, `EEHerd*`)
    pub fn towns_len(&self) -> usize {
        self.list(PlayerList::Towns).len()
    }
    pub fn town_handle(&self, i: usize) -> u64 {
        self.list_at(PlayerList::Towns, i)
    }
    pub fn herds_len(&self) -> usize {
        self.list(PlayerList::Herds).len()
    }
    pub fn herd_handle(&self, i: usize) -> u64 {
        self.list_at(PlayerList::Herds, i)
    }
}

// ============================================================================
// Shared / World (`WorldView`)
// ============================================================================

/// Stable records of a single live game. The owner supplies all addresses
/// together at startup and keeps the records alive across game resets.
#[derive(Debug, Clone, Copy)]
pub struct WorldRecords {
    pub object: usize,
    pub rts: usize,
    pub fields: usize,
    pub game_options: usize,
    pub lobby_options: usize,
}

/// Game-specific publication retained by a read token or Lua interpreter.
/// A view borrows the clock so it never consults another game's worker.
#[derive(Clone, Debug)]
pub struct PublishedWorld {
    pub records: WorldRecords,
    pub clock: std::sync::Arc<SessionClock>,
}

#[derive(Clone, Copy)]
pub struct WorldView<'t> {
    records: WorldRecords,
    clock: Option<&'t SessionClock>,
    _t: PhantomData<&'t RecordRead>,
}

impl<'t> WorldView<'t> {
    fn at(publication: &'t PublishedWorld) -> Self {
        Self { records: publication.records, clock: Some(&publication.clock), _t: PhantomData }
    }
    #[cfg(test)]
    pub(crate) fn fixture(world: &'t super::view_tests::FakeWorld) -> Self {
        use super::view_tests::addr;
        Self {
            records: WorldRecords {
                object: addr(world),
                rts: addr(&world.rts),
                fields: addr(&world.fields),
                game_options: addr(&world.options),
                lobby_options: addr(&world.lobby),
            },
            clock: None,
            _t: PhantomData,
        }
    }
    pub fn handle(&self) -> u64 {
        self.records.object as u64
    }
    #[cfg(test)]
    pub(crate) fn fixture_records(self) -> PublishedWorld {
        PublishedWorld { records: self.records, clock: Default::default() }
    }
    /// `RTSWorld`'s record (`EeRtsWorldFields`)
    pub fn rts(&self) -> Record<'t, EeRtsWorldFields> {
        Record::at(self.records.rts, 0)
    }
    /// `EEWorld`'s record (`EeWorldFields`)
    pub fn fields(&self) -> Record<'t, EeWorldFields> {
        Record::at(self.records.fields, 0)
    }
    /// Safe shared reference to `gWorld.mInfluenceTable`'s Rust table and region size (`None` without one).
    pub fn influence_table(&self) -> Option<(&'t crate::cp::influence::EeCpInfluence, i32)> {
        #[repr(C)]
        struct InfluenceTableHead {
            table: *const crate::cp::influence::EeCpInfluence,
            region_size: i32,
        }
        let raw = self.fields().get().mInfluenceTable as usize;
        if raw == 0 {
            return None;
        }
        let head = Record::<'t, InfluenceTableHead>::at(raw, 0).get();
        let table = head.table as usize;
        (table != 0).then(|| (Record::<'t, crate::cp::influence::EeCpInfluence>::at(table, 0).get(), head.region_size))
    }
    /// `mNumPlayers`
    pub fn num_players(&self) -> u64 {
        self.rts().get().mNumPlayers as u64
    }
    /// `mCurrentPlayer` (the local player's index)
    pub fn current_player_index(&self) -> i64 {
        self.fields().get().mCurrentPlayer as i64
    }
    /// `mPlayers[index]` resolved against `world` without re-entering the global world lock.
    pub fn player_in(&self, world: &'t crate::World, index: usize) -> Option<PlayerView<'t>> {
        if index >= EE_WORLD_PLAYER_SLOTS {
            return None;
        }
        let pid = crate::ids::PlayerId::new(index as u8)?;
        PlayerView::from_world(world, pid)
    }
    /// `GetCurrentPlayer()` resolved against `world` without re-entering the global world lock.
    pub fn current_player_in(&self, world: &'t crate::World) -> Option<PlayerView<'t>> {
        usize::try_from(self.current_player_index()).ok().and_then(|i| self.player_in(world, i))
    }
    /// Nonempty published slots in RTS order. During setup this order can
    /// differ from the installed simulation roster. Read the header once.
    pub(crate) fn published_players(&self) -> impl Iterator<Item = PlayerView<'t>> + 't {
        let rts = self.rts().get();
        rts.mPlayers.iter().take(rts.mNumPlayers as usize).filter_map(|&p| PlayerView::at(p as usize))
    }
    /// `mPlayers[index]` (None past the 17 slots or for an empty slot)
    pub fn player(&self, index: usize) -> Option<PlayerView<'t>> {
        if index >= EE_WORLD_PLAYER_SLOTS {
            return None;
        }
        PlayerView::at(self.rts().get().mPlayers[index] as usize)
    }
    /// `GetCurrentPlayer()`: `mPlayers[mCurrentPlayer]`
    pub fn current_player(&self) -> Option<PlayerView<'t>> {
        usize::try_from(self.current_player_index()).ok().and_then(|i| self.player(i))
    }
    /// `mGameSpeed`
    pub fn game_speed(&self) -> f32 {
        self.rts().get().mGameSpeed
    }
    /// `mPopulationLimit`
    pub fn population_limit(&self) -> i64 {
        self.rts().get().mPopulationLimit as i64
    }
    /// `mPlayerPopulationLimit`
    pub fn player_population_limit(&self) -> i64 {
        self.rts().get().mPlayerPopulationLimit as i64
    }
    /// `mNumberOfWondersToWin`
    pub fn wonders_to_win(&self) -> u64 {
        self.fields().get().mNumberOfWondersToWin as u64
    }
    /// `&mGameOptions` (an `EEGameOptions*`)
    pub fn game_options_handle(&self) -> u64 {
        self.records.game_options as u64
    }
    /// `mGameOptions`' plain members (`EeAppOptionsFields`, at the `EEGameOptions` head's offset: heads.rs)
    pub fn game_options(&self) -> Record<'t, EeAppOptionsFields> {
        Record::at(
            self.game_options_handle() as usize,
            core::mem::offset_of!(crate::world::heads::GameOptionsHead, fields) as u64,
        )
    }
    /// `mLobbyOptions`' plain members (`gGameOptions`, the lobby's: as [`WorldView::game_options`])
    pub fn lobby_options(&self) -> Record<'t, EeAppOptionsFields> {
        let base = self.records.lobby_options;
        Record::at(base, core::mem::offset_of!(crate::world::heads::GameOptionsHead, fields) as u64)
    }
    pub fn victory_enabled(&self) -> bool {
        self.fields().get().mVictoryEnabled
    }
    pub fn game_screen_active(&self) -> bool {
        self.fields().get().mGameScreenActive
    }
    pub fn loading_saved_game(&self) -> bool {
        self.fields().get().mLoadingSavedGame
    }
    pub fn cheats_enabled(&self) -> bool {
        self.fields().get().mCheatsEnabled
    }
    pub fn in_cinematic(&self) -> bool {
        self.fields().get().mInCinematic
    }
    pub fn user_paused(&self) -> bool {
        self.fields().get().mUserPaused
    }
    pub fn using_carbon(&self) -> bool {
        self.fields().get().mUsingCarbon
    }
    pub fn teams_locked(&self) -> bool {
        self.fields().get().mTeamsLocked
    }
    /// `mClearing`
    pub fn clearing(&self) -> bool {
        self.fields().get().mClearing
    }
    /// Read the manager installed on this world while the view is live.
    pub fn weather_enabled(&self) -> bool {
        use super::heads::EnvironmentManagerHead;
        let manager = self.fields().get().mEnvironmentManager;
        if manager.is_null() {
            return false;
        }
        let offset = core::mem::offset_of!(EnvironmentManagerHead, fields);
        Record::<crate::records::EeEnvironmentFields>::at(manager as usize, offset as u64).get().mIsEnabled
    }
    /// Take a fresh copy so callbacks cannot retain the clock lock.
    pub fn physics(&self) -> Option<EeUnitsPhysicsSaved> {
        self.clock?.snapshot()
    }

    pub(crate) fn set_time_of_day_running(&self, enabled: bool) {
        if let Some(clock) = self.clock {
            clock.set_time_of_day_running(enabled);
        }
    }
    /// `gPhysics->mGameTime` (0 before the physics exists)
    pub fn game_time(&self) -> i64 {
        self.physics().map_or(0, |p| p.mGameTime as i64)
    }
    /// `gPhysics->mTickTimeMs` (0 before the physics exists)
    pub fn tick_ms(&self) -> i64 {
        self.physics().map_or(0, |p| p.mTickTimeMs as i64)
    }
    /// The world (`&gWorld`), borrowing `world` directly without a [`WorldRead`] token.
    pub fn from_world(world: &'t crate::World) -> Option<Self> {
        world.published_rts.as_ref().map(Self::at)
    }
    /// `mMap`
    pub fn map(&self) -> Option<MapView<'t>> {
        MapView::at(self.rts().get().mMap as usize)
    }
}

/// Capture the variant with the unit records that depend on it. Game data
/// can then be consulted after releasing the simulation borrow.
pub fn game_variant_id(world: &crate::World) -> usize {
    WorldView::from_world(world).map_or(0, |view| view.game_options().get().mVariant as usize)
}

// ============================================================================
// WP-C: Map, tiles and areas (`MapView`, `TileView`)
// ============================================================================

/// The map (`Map`; its handle is the `Map`'s stable heap address inside `World`).
#[derive(Clone, Copy)]
pub struct MapView<'t> {
    map: &'t crate::world::map::Map,
}

impl<'t> MapView<'t> {
    fn at(object: usize) -> Option<Self> {
        (object != 0).then(|| MapView { map: Record::<'t, crate::world::map::Map>::at(object, 0).get() })
    }
    /// The view of a borrowed [`Map`](crate::world::map::Map).
    pub fn from_map(map: &'t crate::world::map::Map) -> Self {
        MapView { map }
    }
    /// Safe view of `world`'s active [`Map`](crate::world::map::Map).
    pub fn from_world(world: &'t crate::World) -> Option<Self> {
        world.map().map(Self::from_map)
    }
    /// Safe view of `world`'s active [`Map`](crate::world::map::Map) if its handle matches `handle`.
    pub fn from_world_handle(world: &'t crate::World, handle: u64) -> Option<Self> {
        world.map().filter(|m| m.as_handle() == handle).map(Self::from_map)
    }
    /// The view of the map `handle` (None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        let _ = token;
        Self::at(handle as usize)
    }
    /// Underlying [`Map`](crate::world::map::Map) reference.
    pub fn as_map(&self) -> &'t crate::world::map::Map {
        self.map
    }
    pub fn handle(&self) -> u64 {
        self.map.as_handle()
    }
    /// The engine half's record (`EeUnitsRtsMapFields`, the original's RTSMap)
    pub fn rts(&self) -> Record<'t, EeUnitsRtsMapFields> {
        Record { p: std::ptr::from_ref(&self.map.rts), _t: PhantomData }
    }
    /// `EEMap`'s record (`EeUnitsMapFields`)
    pub fn fields(&self) -> Record<'t, EeUnitsMapFields> {
        Record { p: std::ptr::from_ref(&self.map.fields), _t: PhantomData }
    }
    /// `mSize` (tiles per side)
    pub fn size(&self) -> i64 {
        self.map.size()
    }
    /// `mU19561C`: the player count the tiles' visibility words are for
    pub fn player_count(&self) -> u64 {
        self.map.player_count()
    }
    /// `mUnitRegions` (the map's unit regions; null before the map has them)
    pub fn unit_regions(&self) -> *const crate::combat::regions::EeCombatUnitRegions {
        self.map.unit_regions_ref().map_or(std::ptr::null(), std::ptr::from_ref)
    }
    /// Safe shared reference to the map's unit regions for `'t` (`None` before the map has them).
    pub fn unit_regions_ref(&self) -> Option<&'t crate::combat::regions::EeCombatUnitRegions> {
        self.map.unit_regions_ref()
    }
    /// The visibility words per tile (two players a word)
    pub fn visibility_words(&self) -> usize {
        self.map.words_per_tile()
    }
    /// `GetTile(x, y)`: None off the map (the unsigned compare) or where the map has no tile
    pub fn tile(&self, x: i64, y: i64) -> Option<TileView<'t>> {
        self.map.tile(x, y).map(TileView::from_tile)
    }
}

/// A map tile (`Tile`; its handle is the `Tile`'s stable address inside `Map`'s tile buffer).
#[derive(Clone, Copy)]
pub struct TileView<'t> {
    tile: &'t crate::world::map::Tile,
}

impl<'t> TileView<'t> {
    fn at(object: usize) -> Option<Self> {
        (object != 0).then(|| TileView { tile: Record::<'t, crate::world::map::Tile>::at(object, 0).get() })
    }
    /// The view of a borrowed [`Tile`](crate::world::map::Tile).
    pub fn from_tile(tile: &'t crate::world::map::Tile) -> Self {
        TileView { tile }
    }
    /// Safe view of a tile in `world`'s map at `pos`.
    pub fn from_world(world: &'t crate::World, pos: crate::ids::TilePos) -> Option<Self> {
        world.map()?.tile_at_pos(pos).map(Self::from_tile)
    }
    /// Safe view of a tile in `world`'s map by its handle (`None` for 0 or an unknown handle).
    pub fn from_world_handle(world: &'t crate::World, handle: u64) -> Option<Self> {
        let map = world.map()?;
        let idx = map.array_index_of_handle(handle)?;
        map.tile_by_array_index(idx as usize).map(Self::from_tile)
    }
    /// The view of the tile `handle` (None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        let _ = token;
        Self::at(handle as usize)
    }
    /// Underlying [`Tile`](crate::world::map::Tile) reference.
    pub fn as_tile(&self) -> &'t crate::world::map::Tile {
        self.tile
    }
    pub fn handle(&self) -> u64 {
        self.tile.as_handle()
    }
    /// `mTerrainType`
    pub fn terrain_type(&self) -> i64 {
        i64::from(self.tile.terrain_type())
    }
    /// `mHeight`
    pub fn height(&self) -> f32 {
        self.tile.height()
    }
    /// `mAIValue`
    pub fn ai_value(&self) -> i8 {
        self.tile.ai_value()
    }
    /// `mVisibility[word]`, None while the tile has no words.
    pub fn visibility_word(&self, word: usize) -> Option<u32> {
        self.tile.visibility_word(word)
    }
    /// `mVisibility != NULL` (the tile has allocated visibility words).
    pub fn has_visibility(&self) -> bool {
        self.tile.has_visibility()
    }
    /// `GetVisibility(player)`: the player's count in its 16-bit half of the word, as the C++ masks it (0xff); 0
    /// while the tile has no words.
    pub fn visibility(&self, player: usize) -> u32 {
        self.tile.visibility(player)
    }
    /// The units on the tile resolved against `world` without re-entering the global world lock.
    pub fn units_in(&self, world: &'t crate::World) -> impl Iterator<Item = Option<UnitView<'t>>> + 't {
        self.tile.units().iter().copied().map(move |unit| UnitView::from_world_handle(world, unit))
    }
}
