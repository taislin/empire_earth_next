//! One active calamity's numbers and their saved form (`src/Empire Earth/Calamities/EECalamity.cpp`).
//!
//! [`EeCalamityFields`] is the record `EECalamity` derives from: its plain members with their C++ names and types.
//! The linked members stay with the game and are streamed by CalamityFile. Scalar fields keep
//! their original widths, and the first file error terminates either direction of transfer.

// the record keeps the C++ member names; c_long/c_ulong are 32 bits on Windows: the casts are needed elsewhere
#![allow(non_snake_case, clippy::unnecessary_cast)]

/// An active calamity's plain members (`EECalamity` derives from it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCalamityFields {
    /// 1.0 after `Reset`.
    pub mEpicenterFactor: f32,
    pub mFloatPlaceHolder1: f32,
    pub mFloatPlaceHolder2: f32,
    pub mHeight: f32,
    pub mTimeAlive: f32,
    pub mDiscreteUpdateTime: f32,
    pub mTimeElapsedSinceLastUpdate: f32,
    /// The area effect classes keep their contagion helper id here.
    pub mIntPlaceHolder1: i32,
    pub mIntPlaceHolder2: i32,
    pub mTargetUnitID: u32,
    /// The caster unit's id.
    pub mOriginatingUnitID: u32,
    pub mPlayerNumber: u32,
    pub mBoolPlaceHolder1: bool,
    pub mBoolPlaceHolder2: bool,
    pub mInitialized: bool,
    pub mHasTargetLocation: bool,
    pub mHasTargetUnit: bool,
}

/// `class EECalamityClass` (the calamity's class; C++ only).
pub struct EeCxxCalamityClass {
    _opaque: [u8; 0],
}

/// An active calamity's pointer members and effect handle (`EECalamity`'s second record base, after
/// [`EeCalamityFields`]): the units it holds a reference to, its class, its sound nodes.
#[derive(Clone, Copy, Debug)]
pub struct EeCalamityLinks {
    /// referenced (`GetTargetUnit`)
    pub mTargetUnit: *mut crate::world::unit_fields::EeCxxUnit,
    /// referenced (EEEffectManager::CreateEffect's unit)
    pub mCasterUnit: *mut crate::world::unit_fields::EeCxxUnit,
    pub mClass: *mut EeCxxCalamityClass,
    /// `SetSound`/`StopSound`
    pub mSound: *mut crate::world::unit_fields::EeCxxSoundInstance,
    pub mSecondarySound: *mut crate::world::unit_fields::EeCxxSoundInstance,
    /// the effect manager's handle (`kNoEffectHandle` when reset)
    pub mEffectHandle: crate::world::unit_fields::EeUnitsEffectHandle,
    /// saved first, no key (provisional name)
    pub mRectangle: ee_base::math::types::GeRectangle,
    pub mTargetLocation: ee_base::math::types::Ge3DPoint,
    /// saved after the target location (provisional name)
    pub mShakeLocation: ee_base::math::types::Ge3DPoint,
}

/// The tile a calamity remembers (`U2DPoint<unsigned long>`; Load reads a long into a temporary, Save writes a
/// (long) copy).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCalamityTile {
    pub mX: u32,
    pub mY: u32,
}

/// An active calamity's last members (`EECalamity`'s third record base; game core round 25, were a `std::vector` and
/// a `U2DPoint`): the effect generations (six entries from its construction; a load appends what it reads, as
/// `FSLoadVector` did) and the remembered tile. The calamity itself is Rust-made (ee_game gamecpp calamity_objects.rs
/// `calamity_new`, `calamity_delete`).
#[derive(Debug)]
pub struct EeCalamityTail {
    pub mEffectGeneration: Vec<i32>,
    pub mTilePlaceHolder1: EeCalamityTile,
}

use super::calamity_class as cc;
use super::calamity_class::{ClassKey, ClassSnapshot};
use ee_base::math::types::Ge3DPoint;
use std::sync::{Arc, RwLock};

/// Database and unit IDs as received from a goal or scenario command.
#[derive(Clone, Copy, Debug)]
pub enum CastTarget {
    Global,
    Location(i32, i32),
    Unit(u32),
}

#[derive(Clone, Copy, Debug)]
pub struct CastOrder {
    pub class: u32,
    pub caster: u32,
    pub player: u32,
    pub target: CastTarget,
}

/// The game only needs live handles and coordinates to start effects.
/// These are consumed synchronously, after releasing the World borrow.
pub enum Destination {
    Global,
    Location(Ge3DPoint),
    Unit(u64),
}

pub struct ResolvedCast {
    pub caster: u64,
    pub player: u32,
    pub target: Destination,
}

impl CastOrder {
    fn resolve(self, world: &crate::World, class: ClassSnapshot) -> Option<ResolvedCast> {
        use crate::units::uu_cases::world_unit_in;
        if class.handle == 0 {
            return None;
        }
        let target = match (self.target, cc::target_kind(class.kind)) {
            (CastTarget::Global, cc::EE_CALAMITY_TARGET_GLOBAL) => Destination::Global,
            (CastTarget::Location(x, y), cc::EE_CALAMITY_TARGET_LOCATION) => {
                let z = world.map()?.tile(x as u32 as i64, y as u32 as i64)?.height();
                Destination::Location(Ge3DPoint::new(x as f32 + 0.5, y as f32 + 0.5, z))
            }
            (CastTarget::Unit(id), cc::EE_CALAMITY_TARGET_UNIT) => {
                let unit = world_unit_in(world, id);
                if unit == 0 {
                    return None;
                }
                Destination::Unit(unit)
            }
            _ => return None,
        };
        let caster = world_unit_in(world, self.caster);
        // Scenario and projectile casts can omit the caster, except for global casts.
        if caster == 0 && (self.caster != u32::MAX || matches!(target, Destination::Global)) {
            return None;
        }
        Some(ResolvedCast { caster, player: self.player, target })
    }

    /// Resolve against the caller's current map and unit buckets. An unloaded
    /// database emits no record, while a rejected order still records CALC.
    pub fn prepare(self, world: &crate::World) -> Option<PreparedOrder> {
        Self::prepare_from(world, || Some(self))
    }

    /// Check availability before evaluating a projectile's ignition chance.
    /// An unsuccessful roll does not create a cast or write a record.
    pub(crate) fn prepare_from(world: &crate::World, order: impl FnOnce() -> Option<Self>) -> Option<PreparedOrder> {
        let env = &world.shared.environment;
        if !env.calamities.loaded() {
            return None;
        }
        let order = order()?;
        Some(PreparedOrder { order, env: env.clone(), cast: env.calamities.prepare(world, order) })
    }
}

/// Everything needed after releasing the arena, including the class lease.
/// Execute synchronously before unrelated changes can invalidate unit handles.
#[must_use]
pub struct PreparedOrder {
    order: CastOrder,
    env: Arc<crate::world::environment::Environment>,
    cast: Option<(Arc<dyn CalamityClass>, ResolvedCast)>,
}

impl PreparedOrder {
    /// CALC records successful creation even if the subsequent Start failed.
    /// Start emits its own CALT and CALS records before CALC.
    pub fn execute(self) -> bool {
        let ok = self.cast.is_some();
        if let Some((row, cast)) = self.cast {
            row.start(&self.env, cast);
        }
        let recording = &self.env.calamities.recording;
        if recording.active() {
            super::capture_rec::calamity(recording, self.order, ok);
        }
        ok
    }
}

/// A live class owns the native class record, its sounds, effects and functor.
/// The record is released on the game's explicit database destruction pass.
pub trait CalamityClass: std::fmt::Debug + Send + Sync {
    fn snapshot(&self) -> ClassSnapshot;
    fn start(&self, env: &crate::world::environment::Environment, request: ResolvedCast);
}

/// Only the simulation can borrow a class for a synchronous cast. All other
/// readers receive a numeric snapshot, never a reference to game resources.
#[derive(Debug)]
pub struct LoadedClass {
    snapshot: ClassSnapshot,
    owner: Arc<dyn CalamityClass>,
}

impl LoadedClass {
    pub fn new(class: impl CalamityClass + 'static) -> Self {
        Self { snapshot: class.snapshot(), owner: Arc::new(class) }
    }
}

/// World-owned class database and active instances. No game code runs under either lock.
#[derive(Debug, Default)]
pub struct Calamities {
    /// Capture for this session, including casts during a staged load.
    pub recording: Arc<crate::app::capture::Recording>,
    pub(super) cast_depth: std::sync::atomic::AtomicUsize,
    classes: RwLock<Option<Vec<Option<LoadedClass>>>>,
    active: RwLock<Vec<(usize, i32)>>,
}

impl Calamities {
    pub fn loaded(&self) -> bool {
        self.classes.read().unwrap().is_some()
    }

    /// Release in database order, outside the write lock. A cast holds its
    /// lease only through synchronous Start. Destruction runs after simulation
    /// shutdown and must never defer the final release to another thread.
    fn replace(&self, rows: Option<Vec<Option<LoadedClass>>>) -> u32 {
        let old = {
            let mut db = self.classes.write().unwrap();
            if let Some(previous) = db.as_ref() {
                assert!(
                    previous.iter().flatten().all(|row| Arc::strong_count(&row.owner) == 1),
                    "cannot unload during a cast"
                );
            }
            std::mem::replace(&mut *db, rows)
        };
        let Some(previous) = old else { return 0 };
        let count = previous.len() as u32;
        for row in previous {
            drop(row);
        }
        count
    }

    pub fn unload(&self) -> u32 {
        self.replace(None)
    }

    pub fn replace_classes(&self, rows: Vec<Option<LoadedClass>>) {
        self.replace(Some(rows));
    }

    fn prepare(&self, world: &crate::World, order: CastOrder) -> Option<(Arc<dyn CalamityClass>, ResolvedCast)> {
        let db = self.classes.read().unwrap();
        let row = db.as_ref()?.get(order.class as usize)?.as_ref()?;
        let cast = order.resolve(world, row.snapshot)?;
        Some((Arc::clone(&row.owner), cast))
    }

    pub fn class_count(&self) -> u32 {
        self.classes.read().unwrap().as_ref().map_or(0, |rows| rows.len() as u32)
    }

    pub fn class(&self, key: ClassKey) -> Option<ClassSnapshot> {
        let db = self.classes.read().unwrap();
        let rows = db.as_ref()?;
        match key {
            ClassKey::Index(i) => rows.get(i as usize)?.as_ref().map(|row| row.snapshot),
            ClassKey::Handle(h) => rows.iter().flatten().map(|row| row.snapshot).find(|row| h != 0 && h == row.handle),
        }
    }

    pub fn class_index(&self, handle: u64) -> Option<usize> {
        self.classes
            .read()
            .unwrap()
            .as_ref()?
            .iter()
            .position(|row| row.as_ref().map_or(0, |c| c.snapshot.handle) == handle)
    }

    /// The most recently added live instance, in the same order used for saves.
    pub fn last_active(&self, class_enum: i32) -> Option<usize> {
        self.active.read().unwrap().iter().rev().find_map(|&(handle, kind)| (kind == class_enum).then_some(handle))
    }

    pub fn active_count(&self) -> usize {
        self.active.read().unwrap().len()
    }

    pub fn active_handle(&self, index: usize) -> Option<usize> {
        self.active.read().unwrap().get(index).map(|&(handle, _)| handle)
    }

    pub fn active_handles(&self) -> Vec<usize> {
        self.active.read().unwrap().iter().map(|&(handle, _)| handle).collect()
    }

    pub fn is_active(&self, class_enum: i32) -> bool {
        self.active.read().unwrap().iter().any(|&(_, k)| class_enum == k)
    }

    pub fn add_active(&self, handle: usize, class_enum: i32) {
        self.active.write().unwrap().push((handle, class_enum));
    }

    pub fn remove_active(&self, index: usize) {
        self.active.write().unwrap().remove(index);
    }

    pub fn clear_active(&self) {
        self.active.write().unwrap().clear();
    }
}

#[test]
fn calamities_keep_database_holes_and_restore_order_per_world() {
    let a = crate::World::new();
    let b = crate::World::new();
    let index = &a.shared.environment.calamities;
    let row = ClassSnapshot { handle: 17, kind: 23, ..Default::default() };
    impl CalamityClass for FakeClass {
        fn snapshot(&self) -> ClassSnapshot {
            self.0
        }
        fn start(&self, _: &crate::world::environment::Environment, _: ResolvedCast) {
            unreachable!()
        }
    }
    #[derive(Debug)]
    struct FakeClass(ClassSnapshot);
    index.replace_classes(vec![None, Some(LoadedClass::new(FakeClass(row)))]);
    assert!(index.class(ClassKey::Index(0)).is_none());
    assert_eq!(index.class_index(0), Some(0));
    assert_eq!(index.class_index(17), Some(1));
    assert_eq!(index.class(ClassKey::Index(1)).unwrap().kind, 23);
    assert_eq!(index.class(ClassKey::Handle(17)).unwrap().handle, 17);
    assert!(b.shared.environment.calamities.class(ClassKey::Handle(17)).is_none());
    index.add_active(10, 23);
    index.add_active(5, 4);
    index.add_active(7, 23);
    assert_eq!(index.last_active(23), Some(7));
    index.remove_active(0);
    assert_eq!(index.active_handles(), [5, 7]);
    assert!(index.is_active(23));
    assert_eq!(index.last_active(4), Some(5));
    assert!(!b.shared.environment.calamities.is_active(23));
    index.remove_active(1);
    assert!(!index.is_active(23));
    assert_eq!(index.last_active(23), None);
    index.clear_active();
    assert!(index.active_handle(0).is_none());
    index.unload();
    assert!(!index.loaded());
    assert!(index.class(ClassKey::Handle(17)).is_none());

    let owner = crate::world::game_hooks::WorldAccess::new(a);
    owner.update(|w| {
        w.shared.environment.calamities.replace_classes(vec![Some(LoadedClass::new(FakeClass(row)))]);
        assert_eq!(owner.shared().environment.calamities.class_count(), 1);
    });
}

/// `Reset`'s numbers (the C++ releases the units and sounds, clears the class, the effect generations and the effect
/// handle).
pub fn reset(f: &mut EeCalamityFields) {
    f.mEpicenterFactor = 1.0;
    f.mHasTargetLocation = false;
    f.mHasTargetUnit = false;
    f.mOriginatingUnitID = !0;
    f.mTimeAlive = 0.0;
    f.mTargetUnitID = !0;
    f.mDiscreteUpdateTime = 0.0;
    f.mInitialized = false;
    f.mIntPlaceHolder1 = 0;
    f.mTimeElapsedSinceLastUpdate = 0.0;
    f.mIntPlaceHolder2 = 0;
    f.mBoolPlaceHolder1 = false;
    f.mBoolPlaceHolder2 = false;
    f.mHeight = 0.0;
    f.mPlayerNumber = 0;
    f.mFloatPlaceHolder1 = 0.0;
    f.mFloatPlaceHolder2 = 0.0;
}

/// A float's bits as the C++'s `*reinterpret_cast<int32_t*>` read them, widened to `long`.
fn bits(value: f32) -> i32 {
    value.to_bits() as i32 as i32
}

/// `GetOutOfSynchChecksum`: the target location's and the float members' bit patterns, the tile, ids, placeholders,
/// player and flags, summed as the C++'s `long` (wrapping; the tile's `unsigned long`s converted).
pub fn checksum(f: &EeCalamityFields, target: [f32; 3], tile: [u32; 2]) -> i32 {
    let flags = [f.mBoolPlaceHolder1, f.mBoolPlaceHolder2, f.mInitialized, f.mHasTargetLocation, f.mHasTargetUnit];
    let mut sum = bits(target[0]).wrapping_add(bits(target[1]));
    let mut rest = bits(target[2])
        .wrapping_add(tile[0] as i32)
        .wrapping_add(tile[1] as i32)
        .wrapping_add(f.mIntPlaceHolder1)
        .wrapping_add(f.mIntPlaceHolder2)
        .wrapping_add(f.mTargetUnitID as i32)
        .wrapping_add(f.mOriginatingUnitID as i32)
        .wrapping_add(f.mPlayerNumber as i32);
    for flag in flags {
        rest = rest.wrapping_add(flag as i32);
    }
    sum = sum.wrapping_add(rest);
    for value in
        [f.mFloatPlaceHolder1, f.mFloatPlaceHolder2, f.mHeight, f.mDiscreteUpdateTime, f.mTimeElapsedSinceLastUpdate]
    {
        sum = sum.wrapping_add(bits(value));
    }
    sum
}

/// Primitive file operations shared by calamities and area effects.
pub trait CalamityIo {
    fn read_ulong(&mut self, out: &mut u32) -> i32;
    fn read_long(&mut self, out: &mut i32) -> i32;
    fn read_f32(&mut self, out: &mut f32) -> i32;
    fn read_bool(&mut self, out: &mut bool) -> i32;
    fn write_ulong(&mut self, value: u32) -> i32;
    fn write_long(&mut self, value: i32) -> i32;
    fn write_f32(&mut self, value: f32) -> i32;
    fn write_bool(&mut self, value: bool) -> i32;
}

/// Linked records in a calamity save. Only a file with a live calamity implements these operations.
pub trait CalamityFile: CalamityIo {
    fn rectangle(&mut self) -> i32;
    fn target_location(&mut self) -> i32;
    fn shake_location(&mut self) -> i32;
    fn effect_generation(&mut self) -> i32;
    fn class(&mut self) -> i32;
    fn tile_x(&mut self) -> i32;
    fn tile_y(&mut self) -> i32;
    fn effect_handle(&mut self) -> i32;
    fn target_id(&mut self) -> u32;
    fn caster_id(&mut self) -> u32;
}

pub(crate) fn read_ulong<H: CalamityIo>(h: &mut H, field: &mut u32) -> i32 {
    h.read_ulong(field)
}
pub(crate) fn read_long<H: CalamityIo>(h: &mut H, field: &mut i32) -> i32 {
    h.read_long(field)
}
pub(crate) fn read_f32<H: CalamityIo>(h: &mut H, field: &mut f32) -> i32 {
    h.read_f32(field)
}
pub(crate) fn read_bool<H: CalamityIo>(h: &mut H, field: &mut bool) -> i32 {
    h.read_bool(field)
}
pub(crate) fn write_ulong<H: CalamityIo>(h: &mut H, value: u32) -> i32 {
    h.write_ulong(value)
}
pub(crate) fn write_long<H: CalamityIo>(h: &mut H, value: i32) -> i32 {
    h.write_long(value)
}
pub(crate) fn write_f32<H: CalamityIo>(h: &mut H, value: f32) -> i32 {
    h.write_f32(value)
}
pub(crate) fn write_bool<H: CalamityIo>(h: &mut H, value: bool) -> i32 {
    h.write_bool(value)
}

fn check(result: i32) -> Result<(), i32> {
    if result == 0 {
        Ok(())
    } else {
        Err(result)
    }
}

fn header(file: &mut impl CalamityFile) -> Result<(), i32> {
    check(file.rectangle())?;
    check(file.target_location())?;
    check(file.shake_location())?;
    check(file.effect_generation())
}

fn tile_and_effect(file: &mut impl CalamityFile) -> Result<(), i32> {
    check(file.tile_x())?;
    check(file.tile_y())?;
    check(file.effect_handle())
}

pub fn load(file: &mut impl CalamityFile, f: &mut EeCalamityFields) -> i32 {
    load_fields(file, f).err().unwrap_or(0)
}

fn load_fields(file: &mut impl CalamityFile, f: &mut EeCalamityFields) -> Result<(), i32> {
    header(file)?;
    check(file.read_ulong(&mut f.mTargetUnitID))?;
    check(file.class())?;
    check(file.read_f32(&mut f.mEpicenterFactor))?;
    check(file.read_f32(&mut f.mFloatPlaceHolder1))?;
    check(file.read_f32(&mut f.mFloatPlaceHolder2))?;
    check(file.read_f32(&mut f.mHeight))?;
    check(file.read_long(&mut f.mIntPlaceHolder1))?;
    check(file.read_long(&mut f.mIntPlaceHolder2))?;
    check(file.read_f32(&mut f.mTimeAlive))?;
    check(file.read_ulong(&mut f.mOriginatingUnitID))?;
    check(file.read_ulong(&mut f.mPlayerNumber))?;
    check(file.read_f32(&mut f.mDiscreteUpdateTime))?;
    check(file.read_f32(&mut f.mTimeElapsedSinceLastUpdate))?;
    tile_and_effect(file)?;
    check(file.read_bool(&mut f.mBoolPlaceHolder1))?;
    check(file.read_bool(&mut f.mBoolPlaceHolder2))?;
    check(file.read_bool(&mut f.mInitialized))?;
    check(file.read_bool(&mut f.mHasTargetLocation))?;
    check(file.read_bool(&mut f.mHasTargetUnit))
}

pub fn save(file: &mut impl CalamityFile, f: &EeCalamityFields) -> i32 {
    save_fields(file, f).err().unwrap_or(0)
}

fn save_fields(file: &mut impl CalamityFile, f: &EeCalamityFields) -> Result<(), i32> {
    header(file)?;
    let target = file.target_id();
    check(file.write_ulong(target))?;
    check(file.class())?;
    check(file.write_f32(f.mEpicenterFactor))?;
    check(file.write_f32(f.mFloatPlaceHolder1))?;
    check(file.write_f32(f.mFloatPlaceHolder2))?;
    check(file.write_f32(f.mHeight))?;
    check(file.write_long(f.mIntPlaceHolder1))?;
    check(file.write_long(f.mIntPlaceHolder2))?;
    check(file.write_f32(f.mTimeAlive))?;
    let caster = file.caster_id();
    check(file.write_ulong(caster))?;
    check(file.write_ulong(f.mPlayerNumber))?;
    check(file.write_f32(f.mDiscreteUpdateTime))?;
    check(file.write_f32(f.mTimeElapsedSinceLastUpdate))?;
    tile_and_effect(file)?;
    check(file.write_bool(f.mBoolPlaceHolder1))?;
    check(file.write_bool(f.mBoolPlaceHolder2))?;
    check(file.write_bool(f.mInitialized))?;
    check(file.write_bool(f.mHasTargetLocation))?;
    check(file.write_bool(f.mHasTargetUnit))
}

#[cfg(test)]
#[path = "calamity_record_tests.rs"]
mod tests;
