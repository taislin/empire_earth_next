//! The unit host's plain reads and stores (the units' lane, round 13): the `EE_UNITS_CU_*` statements of
//! `ee_units_cu_host` (EEComplexUnit.cpp) that only read or write a member of the unit's, another unit's, a class's,
//! a class upgrade's or a player's Rust record (or a pointer member the world layout registers) are answered here,
//! before the game's host is asked ([`cu_view`], from cu_body.rs `Game::cu`). Each answer has the C++ statement's
//! type conversion: a `long` sign-extends, an `unsigned long`, a `uint32_t` or a float's bits zero-extend, a pointer
//! is its address, a `bool` 0 or 1.

use crate::units::atc;
use crate::units::cu_body::*;
use crate::units::cu_cargo::*;
use crate::units::cu_dump::*;
use crate::units::cu_life::*;
use crate::units::cu_misc::*;
use crate::units::cu_more::*;
use crate::units::cu_small::*;
use crate::units::cu_world::*;
use crate::units::eu_body::{EE_UNITS_EU_DO_MOVE_TO, EE_UNITS_EU_DO_SET_HIT_POINTS};
use crate::units::goals;
use crate::units::rec;
use crate::units::u12a_small::*;
use crate::units::uc_is::{EE_UNITS_UC_IS_AIR_BASE, EE_UNITS_UC_IS_TRANSPORT};
use crate::world::player_fields::EeUnitsPlayerFields;
use crate::world::unit_fields::{
    EeUnitsComplexUnitFields, EeUnitsOrbital, EeUnitsRtsUnitFields, EeUnitsUnitFields, EeUnitsWheel,
};
use crate::world::WorldRead;

/// `kGoalBuildRepair` (an `EEUnitGoal`'s `mKind`)
const CU_VIEW_GOAL_BUILD_REPAIR: u8 = 4;
/// `kUnitCategoryAirplane`, `kUnitCategoryPlanetSpaceship`
const CU_VIEW_CATEGORY_AIRPLANE: u32 = 3;
const CU_VIEW_CATEGORY_PLANET_SPACESHIP: u32 = 34;

fn pm<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn pc<T>(h: u64) -> *const T {
    std::ptr::with_exposed_provenance(h as usize)
}

/// An `Option<UnitId>` as the host's transitional `u64` handle answer (`0` when `None`).
fn uh(id: Option<crate::ids::UnitId>) -> i64 {
    rec::unit_handle(id) as i64
}

/// Reads a saved unit ID from `unit`'s load-time pending refs (`0` when none were loaded).
fn pending_ref(unit: u64, f: impl FnOnce(&crate::world::unit::PendingComplexUnitRefs) -> u32) -> u32 {
    rec::with_unit(unit, |u| u.pending_load_refs().map_or(0, f)).unwrap_or(0)
}

/// `player->mAirTraffic[kind - 1]`
fn player_atc(player: u64, kind: i64) -> Option<crate::ids::AtcId> {
    crate::units::uc_view::player_atc(player, kind)
}

fn p(h: u64) -> *mut std::ffi::c_void {
    pm(h)
}

fn long(v: i32) -> i64 {
    v as i64
}

fn ulong(v: u32) -> i64 {
    v as u64 as i64
}

fn bits(v: f32) -> i64 {
    i64::from(v.to_bits())
}

/// The low 32 bits of an `unsigned long` (the C++ `(uint32_t)` cast; a no-op where `long` is 32-bit)
#[allow(clippy::unnecessary_cast)]
fn low32(v: u32) -> u32 {
    v as u32
}

fn float(b: i64) -> f32 {
    f32::from_bits(b as u32)
}

/// Tile `tile`'s visibility count for `player` above `above` or the player's `mSeesAll` (`EETile::IsVisibleTo`: 0,
/// `IsSeenBy`: 1; false for no tile).
pub(crate) fn tile_seen(tile: u64, player: u64, above: u32) -> bool {
    crate::world::game_hooks::with_world(|w| {
        let p = w.player_by_handle(player);
        let t = w.map().and_then(|m| m.array_index_of_handle(tile).and_then(|idx| m.tile_by_array_index(idx as usize)));
        match (t, p) {
            (Some(tile), Some(p)) => tile.visibility(p.raw_id() as usize) > above || p.rts.mSeesAll,
            _ => false,
        }
    })
}

thread_local! {
    /// RepairPointers' new turret angles (the C++'s `sRepairTurrets`)
    static REPAIR_TURRETS: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    /// `SetGraphic`'s scratch turret angles while resizing `mTurretAngles`
    static SCRATCH_TURRETS: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    /// `SwapGraphic`'s scratch orbitals while replacing `mOrbitals`
    static SCRATCH_ORBITALS: std::cell::RefCell<Vec<EeUnitsOrbital>> = const { std::cell::RefCell::new(Vec::new()) };
    /// `SwapGraphic`'s scratch wheels while replacing `mWheels`
    static SCRATCH_WHEELS: std::cell::RefCell<Vec<EeUnitsWheel>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Writes one scratch orbital during `SwapGraphic` (called by `ee_game::gamecpp::unit_complex_host`).
pub fn set_scratch_orbital(index: usize, part: EeUnitsOrbital) {
    SCRATCH_ORBITALS.with_borrow_mut(|v| v[index] = part);
}

/// Writes one scratch wheel during `SwapGraphic` (called by `ee_game::gamecpp::unit_complex_host`).
pub fn set_scratch_wheel(index: usize, part: EeUnitsWheel) {
    SCRATCH_WHEELS.with_borrow_mut(|v| v[index] = part);
}

use crate::ids::{GoalId, PatrolGroupId};
use crate::units::rec::{with_unit, with_unit_mut};

/// A unit object's records, by its handle.
#[derive(Clone, Copy)]
struct U(u64);

impl U {
    fn rts(self) -> *mut EeUnitsRtsUnitFields {
        with_unit_mut(self.0, |u| std::ptr::addr_of_mut!(u.rts)).unwrap_or(std::ptr::null_mut())
    }
    fn uf(self) -> *mut EeUnitsUnitFields {
        with_unit_mut(self.0, |u| std::ptr::addr_of_mut!(u.unit)).unwrap_or(std::ptr::null_mut())
    }
    fn cx(self) -> *mut EeUnitsComplexUnitFields {
        with_unit_mut(self.0, |u| std::ptr::addr_of_mut!(u.complex)).unwrap_or(std::ptr::null_mut())
    }
    /// `mPlayer` (an `EEPlayer*`)
    fn player(self) -> u64 {
        rec::unit_player_handle(self.0)
    }
    fn set_player(self, player: u64) {
        let fallback_pid = if player != 0 {
            crate::units::player::with_player(player, crate::world::Player::player_id).flatten()
        } else {
            None
        };
        crate::world::game_hooks::with_world_mut(|w| {
            let pid = if player == 0 {
                None
            } else if let Some(id) = w.player_id_of_addr(player as usize) {
                Some(id)
            } else if let Some(id) = fallback_pid {
                w.stage_player(id, player as usize);
                Some(id)
            } else {
                None
            };
            if let Some(u) = rec::unit_mut_in(w, self.0) {
                u.rts.mPlayer = pid;
            }
        });
    }
    /// `mTile`
    fn tile(self) -> u64 {
        rec::unit_tile_handle(self.0)
    }
    fn set_tile(self, pos: Option<crate::ids::TilePos>) {
        with_unit_mut(self.0, |u| u.rts.mTile = pos);
    }
    /// `mTileNode`
    fn tile_node(self) -> u64 {
        with_unit(self.0, |u| crate::ids::TileNodeHandle::opt_u64(u.rts.mTileNode)).unwrap_or(0)
    }
    /// `mObjectKind`
    fn object_kind(self) -> u8 {
        with_unit(self.0, |u| u.rts.mObjectKind.mValue).unwrap_or(0)
    }
    fn set_object_kind(self, kind: u8) {
        with_unit_mut(self.0, |u| u.rts.mObjectKind.mValue = kind);
    }
    /// `mInUnitStore`
    fn in_store(self) -> bool {
        with_unit(self.0, |u| u.rts.mInUnitStore).unwrap_or(false)
    }
    fn set_in_store(self, v: bool) {
        with_unit_mut(self.0, |u| u.rts.mInUnitStore = v);
    }
    /// `mNext`
    fn next_unit(self) -> u64 {
        rec::with_units(|units| units.get_by_handle(self.0).map_or(0, |u| units.handle_of_opt(u.rts.mNext)))
    }
    /// `mPhysicalModel.frame`
    fn frame(self) -> u32 {
        with_unit(self.0, |u| u.physical_model.frame).unwrap_or(0)
    }
    fn set_frame(self, frame: u32) {
        with_unit_mut(self.0, |u| u.physical_model.frame = frame);
    }
    /// `mPhysicalModel.scale`
    fn scale(self) -> f32 {
        with_unit(self.0, |u| u.physical_model.scale).unwrap_or(0.0)
    }
    /// `mPhysicalModel.location`
    fn transform(self) -> ee_base::math::types::GeTransformation {
        with_unit(self.0, |u| u.physical_model.location).unwrap_or_default()
    }
    /// `mComplexUnit`
    fn complex(self) -> U {
        U(rec::with_units(|units| units.get_by_handle(self.0).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit))))
    }
    /// `mCargo.size()`
    fn cargo_len(self) -> u64 {
        with_unit(self.0, |u| u.complex.mCargo.len() as u64).unwrap_or(0)
    }
    /// `mCargo[i]`
    fn cargo(self, i: u64) -> u64 {
        rec::with_units(|units| {
            units.get_by_handle(self.0).map_or(0, |u| units.handle_of_opt(u.complex.mCargo[i as usize]))
        })
    }
    /// `mBuildQueue.size()`
    fn queue_len(self) -> u64 {
        with_unit(self.0, |u| u.complex.mBuildQueue.len() as u64).unwrap_or(0)
    }
    /// `mBuildQueue[i]`
    fn queue_entry(self, i: u64) -> crate::world::unit_fields::EeUnitsProductionEntry {
        with_unit(self.0, |u| u.complex.mBuildQueue[i as usize]).unwrap_or_default()
    }
    fn set_queue_tech(self, i: u64, tech: i32) {
        with_unit_mut(self.0, |u| u.complex.mBuildQueue[i as usize].mTechnology = tech);
    }
    /// `mCommand ? mCommand->mType : 0`
    fn command_type(self) -> i64 {
        crate::units::goal_obj::with_world_read(|t| {
            crate::units::rec::unit_view(t, self.0).map_or(0, |u| i64::from(u.command_type()))
        })
    }
    /// `mGoalState` (0: none) and its `mKind`
    fn goal_kind(self) -> Option<u8> {
        let goal = with_unit(self.0, |u| u.complex.mGoalState.map_or(0, GoalId::to_raw)).unwrap_or(0);
        (goal != 0).then(|| crate::units::goal_obj::goal_kind_at(goal as usize))
    }
    /// `mPhysicalModel.GetLocation()`'s x, y, z (the transformation's last column)
    fn location(self, i: usize) -> f32 {
        with_unit(self.0, |u| u.physical_model.location.m[i][3]).unwrap_or(0.0)
    }
}

/// A player's records, by its handle.
#[derive(Clone, Copy)]
struct P(u64);

impl P {
    fn with_fields<R: Default>(self, f: impl FnOnce(&EeUnitsPlayerFields) -> R) -> R {
        crate::units::rec::with_player_ref(self.0, |p| f(&p.fields)).unwrap_or_default()
    }
    fn with_fields_mut<R: Default>(self, f: impl FnOnce(&mut EeUnitsPlayerFields) -> R) -> R {
        crate::units::rec::with_player_mut(self.0, |p| f(&mut p.fields)).unwrap_or_default()
    }
    /// `mComputerPlayer != NULL`
    fn has_computer(self) -> bool {
        crate::units::host_fwd::with_player(self.0, |p| !p.objects.mComputerPlayer.is_null()).unwrap_or(false)
    }
    /// `mHumanPlayer != NULL`
    fn has_human(self) -> bool {
        crate::units::host_fwd::with_player(self.0, |p| !p.objects.mHumanPlayer.is_null()).unwrap_or(false)
    }
    /// `mEnemies[other's mPlayerID]`
    fn enemy_of(self, other: P) -> u32 {
        crate::world::game_hooks::with_world(|w| {
            let a = w.player_id_of_addr(self.0 as usize).and_then(|id| w.player(id))?;
            let b = w.player_id_of_addr(other.0 as usize).and_then(|id| w.player(id))?;
            Some(a.saved.mEnemies[b.raw_id() as usize])
        })
        .unwrap_or(0)
    }
}

/// `a->mPlayer->mEnemies[b->mPlayer->GetPlayerID()]` of two units (the players' records in place)
pub(crate) fn units_enemy_state(a: u64, b: u64) -> u32 {
    P(U(a).player()).enemy_of(P(U(b).player()))
}

/// `kUnitCategorySubmergedNaval`, `kUnitCategorySeaAnimal`, `kActionUnderAttack`
const CU_VIEW_CATEGORY_SUBMERGED_NAVAL: u32 = 10;
const CU_VIEW_CATEGORY_SEA_ANIMAL: u32 = 27;
const CU_VIEW_ACTION_UNDER_ATTACK: i64 = 2018;

/// `ee_units_cu_body(what, unit, a, b, c)` (an `EEComplexUnit` member's Rust body); the host's 0
fn body(what: i32, unit: u64, a: i64, b: i64, c: i64) -> i64 {
    crate::units::cu_body::game::run_body(what, unit, (a, b, c));
    0
}

/// `mIsDisabled && !IsProtected()` of a complex unit (protected: disabled, by reason 0x1a or 0x1c)
fn disabled_unprotected(u: U) -> bool {
    with_unit(u.0, |unit| {
        let disabled = unit.complex.mIsDisabled;
        let reason = unit.complex.mDisabledReason;
        disabled && !(disabled && (reason == 0x1a || reason == 0x1c))
    })
    .unwrap_or(false)
}

/// `gWorld.mMap->GetTile(x, y)` (0 off the map or without a map; the arguments as the `unsigned long`s it takes)
pub(crate) fn map_tile(x: i64, y: i64) -> i64 {
    let ux = x as i32 as u32 as u64 as i64;
    let uy = y as i32 as u32 as u64 as i64;
    crate::units::host_fwd::with_map(|m| m.tile(ux, uy).map_or(0, |tile| tile.as_handle() as i64)).unwrap_or(0)
}

/// `gWorld.mMap` (0: none)
fn world_map() -> u64 {
    crate::units::host_fwd::world_map()
}

/// `gPhysics->mGameTime` (the physics' `long`)
pub(crate) fn game_time() -> i64 {
    crate::units::goal_obj::with_world_read(|t| crate::world::WorldView::global(t).map_or(0, |w| w.game_time()))
}

std::thread_local! {
    /// TakeHit's hit formula answer (the C++ `sHitOut`)
    static CU_VIEW_HIT_OUT: std::cell::Cell<crate::combat::EeCombatHitPointsOut> =
        const { std::cell::Cell::new(crate::combat::EeCombatHitPointsOut { hit_points: 0, badly_hurt: 0 }) };
}

/// The answer of `ee_units_cu_host`'s statement `op` when it is a plain record read or store (None: the game's
/// host answers it).
///
/// # Safety
/// As the host's: `unit` is the live complex unit of the body (0 for the pool's statements), `a` the statement's
/// object, on the simulation thread inside the C++ member that handed over the unit.
pub(crate) unsafe fn cu_view(op: i32, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let u = U(unit);
    let o = U(a);
    // the host's `theClass`: the class `a`, else the unit's
    let with_the_class = |f: fn(&crate::world::UnitClass) -> i64| -> i64 {
        crate::world::game_hooks::with_world(|w| {
            let cls =
                if a != 0 { w.unit_classes().by_handle(a)? } else { w.class(rec::unit_in(w, unit)?.unit.mUnitClass?)? };
            Some(f(cls))
        })
        .unwrap_or(0)
    };
    let v = match op {
        // units round 17 (fork A): the math members are the record's (cu_dump.rs, cu_life.rs, cu_misc.rs)
        EE_UNITS_CU_DUMP_ANGULAR_VELOCITY => {
            let v = with_unit(unit, |x| x.complex.mAngularVelocity).unwrap_or_default();
            f[0] = match b {
                0 => v.yaw,
                1 => v.pitch,
                _ => v.roll,
            };
            0
        }
        EE_UNITS_CU_DUMP_PROJECTILE_START => {
            let v = with_unit(unit, |x| x.complex.mProjectileStart).unwrap_or_default();
            f[0] = match b {
                0 => v.x,
                1 => v.y,
                _ => v.z,
            };
            0
        }
        EE_UNITS_CU_TIME_WARP_COLOR => {
            // `SetColor(kTimeWarpColor)`
            with_unit_mut(unit, |x| {
                x.complex.mColor = ee_base::math::types::GeColor { red: 0.2, green: 0.2, blue: 1.0 };
            });
            0
        }
        EE_UNITS_CU_COPY_PROJECTILE_START => {
            if let Some(val) = with_unit(a, |x| x.complex.mProjectileStart) {
                with_unit_mut(unit, |x| x.complex.mProjectileStart = val);
            }
            0
        }
        EE_UNITS_CU_COPY_ANGULAR_VELOCITY => {
            if let Some(val) = with_unit(a, |x| x.complex.mAngularVelocity) {
                with_unit_mut(unit, |x| x.complex.mAngularVelocity = val);
            }
            0
        }
        EE_UNITS_CU_COPY_ORIENTATION => {
            if let Some(val) = with_unit(a, |x| x.complex.mOrientation) {
                with_unit_mut(unit, |x| x.complex.mOrientation = val);
            }
            0
        }
        EE_UNITS_CU_COPY_CONTACT_LOCATION => {
            if let Some(val) = with_unit(a, |x| x.complex.mInitialContactLocation) {
                with_unit_mut(unit, |x| x.complex.mInitialContactLocation = val);
            }
            0
        }
        EE_UNITS_CU_COPY_LAST_MAP_POSITION => {
            if let Some(val) = with_unit(a, |x| x.complex.mLastMapPosition) {
                with_unit_mut(unit, |x| x.complex.mLastMapPosition = val);
            }
            0
        }
        EE_UNITS_CU_COPY_U0DC => {
            if let Some(val) = with_unit(a, |x| x.complex.mU0DC) {
                with_unit_mut(unit, |x| x.complex.mU0DC = val);
            }
            0
        }
        EE_UNITS_CU_RESET_LAST_MAP_POSITION => {
            with_unit_mut(unit, |x| x.complex.mLastMapPosition = ee_base::math::types::Ge3DPoint::default());
            0
        }
        EE_UNITS_CU_RESET_U0DC_X => {
            with_unit_mut(unit, |x| x.complex.mU0DC.x = -10000.0);
            0
        }
        EE_UNITS_CU_RESET_U0DC_Y => {
            with_unit_mut(unit, |x| x.complex.mU0DC.y = -10000.0);
            0
        }
        EE_UNITS_CU_RESET_PROJECTILE_START => {
            with_unit_mut(unit, |x| x.complex.mProjectileStart = ee_base::math::types::Ge3DPoint::default());
            0
        }
        EE_UNITS_CU_RESET_PITCH => {
            with_unit_mut(unit, |x| x.complex.mAngularVelocity.pitch = 0.0);
            0
        }
        EE_UNITS_CU_RESET_YAW => {
            with_unit_mut(unit, |x| x.complex.mAngularVelocity.yaw = 0.0);
            0
        }
        EE_UNITS_CU_RESET_ROLL => {
            with_unit_mut(unit, |x| x.complex.mAngularVelocity.roll = 0.0);
            0
        }
        EE_UNITS_CU_RESET_ORIENTATION => {
            with_unit_mut(unit, |x| x.complex.mOrientation = x.complex.mAngularVelocity);
            0
        }
        EE_UNITS_CU_RESET_BLUE => {
            with_unit_mut(unit, |x| x.complex.mColor.blue = 1.0);
            0
        }
        EE_UNITS_CU_RESET_GREEN => {
            with_unit_mut(unit, |x| x.complex.mColor.green = 1.0);
            0
        }
        EE_UNITS_CU_RESET_RED => {
            with_unit_mut(unit, |x| x.complex.mColor.red = 1.0);
            0
        }
        // units round 16 (fork C): the air traffic calls on the unit's player's controller
        EE_UNITS_CU_ATC_REMOVE_AIRPORT => {
            if let Some(c) = player_atc(u.player(), b) {
                atc::ee_units_atc_remove_airport(c, p(unit));
            }
            0
        }
        EE_UNITS_CU_ATC_REMOVE_CARGO => {
            if let Some(c) = player_atc(u.player(), b) {
                atc::host_remove_cargo_weight(c, p(unit));
            }
            0
        }
        EE_UNITS_CU_ATC_ADD_AIRPORT => {
            if let Some(c) = player_atc(u.player(), b) {
                atc::host_add_airport(c, p(unit));
            }
            0
        }
        EE_UNITS_CU_PART_ATC_ADD_AIRPORT => {
            if let Some(control) = player_atc(b as u64, c) {
                atc::host_add_airport(control, p(a));
            }
            0
        }
        EE_UNITS_CU_ATC_CLEAR_AIRPORT_QUEUE => {
            let kind = rec::with_unit_class(unit, |_, cls| long(cls.fields.mAirTrafficType)).unwrap_or(0);
            if let Some(c) = player_atc(u.player(), kind) {
                atc::host_clear_airport_queue(c, p(unit), b as u32 as i32);
            }
            0
        }
        // units round 14: CanReachTile's destination (the tile's corner and height, into f) and
        // attach point (unused: the C++ statics until then)
        EE_UNITS_CU_SET_DESTINATION => {
            let tile = map_tile(b, c);
            if tile == 0 {
                return None;
            }
            f[0] = b as i32 as f32;
            f[1] = c as i32 as f32;
            f[2] = rec::with_tile_mut(tile as u64, |t| t.height()).unwrap_or(0.0);
            0
        }
        EE_UNITS_CU_APPROACH_ATTACH => {
            crate::units::uu_fill::game::ee_units_lf_attach_point(unit, &mut [0.0; 3]);
            0
        }
        // the unit's own members
        EE_UNITS_CU_T_WEAPON_TAG => with_unit(unit, |x| i64::from(low32(x.complex.mWeaponTagPoint))).unwrap_or(0),
        EE_UNITS_CU_T_SET_OWNER_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mOwner = id);
            0
        }
        EE_UNITS_CU_S_HAS_SOUND => with_unit(unit, |x| i64::from(x.complex.mSound.is_some())).unwrap_or(0),
        EE_UNITS_CU_S_SET_SOUND => {
            with_unit_mut(unit, |x| x.complex.mSound = crate::ids::SoundInstanceHandle::from_u64(a));
            0
        }
        EE_UNITS_CU_S_HEAL_EFFECT_NONE => {
            with_unit(unit, |x| i64::from(x.complex.mHealEffect.mValue == u32::MAX)).unwrap_or(0)
        }
        EE_UNITS_CU_S_CLEAR_HEAL_EFFECT | EE_UNITS_CU_RESET_HEAL_EFFECT => {
            with_unit_mut(unit, |x| x.complex.mHealEffect.mValue = u32::MAX);
            0
        }
        EE_UNITS_CU_CONVERSION_IS_NONE => {
            with_unit(unit, |x| i64::from(x.complex.mConversionEffect.mValue == u32::MAX)).unwrap_or(0)
        }
        EE_UNITS_CU_RESET_CONVERSION_EFFECT => {
            with_unit_mut(unit, |x| x.complex.mConversionEffect.mValue = u32::MAX);
            0
        }
        EE_UNITS_CU_FIRE_EFFECT => with_unit(unit, |x| i64::from(x.complex.mFireEffect.mValue)).unwrap_or(0),
        EE_UNITS_CU_CLEAR_FIRE_EFFECT | EE_UNITS_CU_RESET_FIRE_EFFECT => {
            with_unit_mut(unit, |x| x.complex.mFireEffect.mValue = 0);
            0
        }
        EE_UNITS_CU_S_SET_INVALID => {
            with_unit_mut(unit, |x| x.rts.mIsValid = false);
            0
        }
        EE_UNITS_CU_HIT_POINTS | EE_UNITS_CUM_HIT_POINTS => with_unit(unit, |x| long(x.unit.mHitPoints)).unwrap_or(0),
        EE_UNITS_CU_PREVIOUS_PART => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mPreviousPart))
        }) as i64,
        EE_UNITS_CU_NEXT_PART => {
            rec::with_units(|units| units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mNextPart)))
                as i64
        }
        EE_UNITS_CU_IS_BUILT | EE_UNITS_CUM_IS_BUILT => with_unit(unit, |x| i64::from(x.complex.mIsBuilt)).unwrap_or(0),
        EE_UNITS_CU_LAST_ATTACKER => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mLastAttacker))
        }) as i64,
        EE_UNITS_CU_CLEAR_LAST_ATTACKER => {
            with_unit_mut(unit, |x| x.complex.mLastAttacker = None);
            0
        }
        EE_UNITS_CU_OWNER => {
            rec::with_units(|units| units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mOwner)))
                as i64
        }
        EE_UNITS_CU_CLEAR_OWNER => {
            with_unit_mut(unit, |x| x.complex.mOwner = None);
            0
        }
        EE_UNITS_CU_HOLDER => {
            rec::with_units(|units| units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mHolder)))
                as i64
        }
        EE_UNITS_CU_CLEAR_HOLDER_FIELD => {
            with_unit_mut(unit, |x| x.complex.mHolder = None);
            0
        }
        EE_UNITS_CU_CONTAINER => {
            rec::with_units(|units| units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mContainer)))
                as i64
        }
        EE_UNITS_CU_CLEAR_CONTAINER => {
            with_unit_mut(unit, |x| x.complex.mContainer = None);
            0
        }
        EE_UNITS_CU_CLEAR_GOAL_STATE => {
            with_unit_mut(unit, |x| x.complex.mGoalState = None);
            0
        }
        EE_UNITS_CU_CLEAR_ACTIVE_GOAL => {
            with_unit_mut(unit, |x| x.complex.mActiveGoal = None);
            0
        }
        EE_UNITS_CU_CURRENT_RESEARCH => with_unit(unit, |x| long(x.complex.mCurrentResearch)).unwrap_or(0),
        EE_UNITS_CU_SET_CURRENT_RESEARCH => {
            with_unit_mut(unit, |x| x.complex.mCurrentResearch = b as i32);
            0
        }
        EE_UNITS_CU_SOUND => {
            with_unit(unit, |x| crate::ids::SoundInstanceHandle::opt_raw(x.complex.mSound) as i64).unwrap_or(0)
        }
        EE_UNITS_CU_CLEAR_SOUND => {
            with_unit_mut(unit, |x| x.complex.mSound = None);
            0
        }
        EE_UNITS_CU_PATROL_GROUP => {
            with_unit(unit, |x| x.complex.mPatrolGroup.map_or(0, PatrolGroupId::to_raw) as i64).unwrap_or(0)
        }
        EE_UNITS_CU_CLEAR_PATROL_GROUP => {
            with_unit_mut(unit, |x| x.complex.mPatrolGroup = None);
            0
        }
        EE_UNITS_CU_SET_PATROL_GROUP_FIELD => {
            with_unit_mut(unit, |x| x.complex.mPatrolGroup = PatrolGroupId::from_raw(a));
            0
        }
        EE_UNITS_CU_CLEAR_PREVIOUS_PART => {
            with_unit_mut(unit, |x| x.complex.mPreviousPart = None);
            0
        }
        EE_UNITS_CU_CLEAR_NEXT_PART => {
            with_unit_mut(unit, |x| x.complex.mNextPart = None);
            0
        }
        EE_UNITS_CU_HOME_BASE => {
            rec::with_units(|units| units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mHomeBase)))
                as i64
        }
        EE_UNITS_CU_CLEAR_HOME_BASE => {
            with_unit_mut(unit, |x| x.complex.mHomeBase = None);
            0
        }
        EE_UNITS_CU_MINE => {
            rec::with_units(|units| units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mMine)))
                as i64
        }
        EE_UNITS_CU_CLEAR_MINE => {
            with_unit_mut(unit, |x| x.complex.mMine = None);
            0
        }
        EE_UNITS_CU_FOUNDATION_FIELD => with_unit(unit, |x| i64::from(x.complex.mIsFoundation)).unwrap_or(0),
        EE_UNITS_CU_CLEAR_FOUNDATION => {
            with_unit_mut(unit, |x| x.complex.mIsFoundation = false);
            0
        }
        EE_UNITS_CU_SET_FOUNDATION => {
            with_unit_mut(unit, |x| x.complex.mIsFoundation = b != 0);
            0
        }
        EE_UNITS_CU_SET_PRODUCTION_TIME => {
            with_unit_mut(unit, |x| x.complex.mProductionTime = b as i32);
            0
        }
        EE_UNITS_CU_HAS_COMMAND => with_unit(unit, |x| i64::from(x.complex.mCommand.is_some())).unwrap_or(0),
        EE_UNITS_CU_COMMAND_TYPE | EE_UNITS_CU_COMMAND_KIND => u.command_type(),
        EE_UNITS_CU_ANIMATION => with_unit(unit, |x| ulong(x.complex.mAnimation)).unwrap_or(0),
        EE_UNITS_CU_SET_ANIMATION_FIELD => {
            with_unit_mut(unit, |x| x.complex.mAnimation = b as i32 as u32);
            0
        }
        EE_UNITS_CU_CLEAR_ANIMATION_TIME => {
            with_unit_mut(unit, |x| x.complex.mAnimationTime = 0);
            0
        }
        EE_UNITS_CU_SET_PAUSED => {
            with_unit_mut(unit, |x| x.complex.mIsAnimationPaused = b != 0);
            0
        }
        EE_UNITS_CU_PM_FRAME => long(u.frame() as i32),
        EE_UNITS_CU_DUMP_FRAME => ulong(u.frame()),
        EE_UNITS_CU_PLAYER => u.player() as i64,
        EE_UNITS_CU_HAS_PLAYER => i64::from(u.player() != 0),
        EE_UNITS_CU_LOCATION_X => bits(u.location(0)),
        EE_UNITS_CU_LOCATION_Y => bits(u.location(1)),
        EE_UNITS_CU_QUEUE_SIZE | EE_UNITS_CUM_BUILD_QUEUE_SIZE => u.queue_len() as i64,
        EE_UNITS_CU_QUEUE_EMPTY => i64::from(u.queue_len() == 0),
        EE_UNITS_CU_QUEUE_FRONT_TECHNOLOGY => long(u.queue_entry(0).mTechnology),
        EE_UNITS_CU_QUEUE_FRONT_FLAG => long(u.queue_entry(0).mFlag),
        EE_UNITS_CU_QUEUE_BACK_TECHNOLOGY => long(u.queue_entry(u.queue_len().wrapping_sub(1)).mTechnology),
        EE_UNITS_CU_QUEUE_TECHNOLOGY_AT => long(u.queue_entry(b as u64).mTechnology),
        EE_UNITS_CU_QUEUE_SET_TECHNOLOGY_AT => {
            u.set_queue_tech(b as u64, c as i32);
            0
        }
        EE_UNITS_CU_CARGO_ROOM => with_unit(unit, |x| long(x.complex.mCargoRoom)).unwrap_or(0),
        EE_UNITS_CU_SET_CARGO_ROOM => {
            with_unit_mut(unit, |x| x.complex.mCargoRoom = b as i32);
            0
        }
        EE_UNITS_CU_GARRISON_COUNT => with_unit(unit, |x| long(x.complex.mGarrisonCount)).unwrap_or(0),
        EE_UNITS_CU_SET_GARRISON_COUNT => {
            with_unit_mut(unit, |x| x.complex.mGarrisonCount = b as i32);
            0
        }
        EE_UNITS_CU_GARRISON_POPULATION => with_unit(unit, |x| long(x.complex.mGarrisonPopulation)).unwrap_or(0),
        EE_UNITS_CU_SET_GARRISON_POPULATION => {
            with_unit_mut(unit, |x| x.complex.mGarrisonPopulation = b as i32);
            0
        }
        EE_UNITS_CU_CARGO_COUNT | EE_UNITS_CU_CARGO_SIZE | EE_UNITS_CU_NUM_CARGO_UNITS => u.cargo_len() as i64,
        EE_UNITS_CU_CARGO_AT => u.cargo(b as u32 as u64) as i64,
        EE_UNITS_CU_CARGO_ID_AT => rec::with_units(|units| {
            let cid = units.get_by_handle(unit)?.complex.mCargo[b as u32 as usize]?;
            Some(ulong(units.get(cid)?.rts.mUnitID))
        })
        .unwrap_or(0),
        EE_UNITS_CU_TILE_X_FIELD | EE_UNITS_CU_GET_TILE_X => with_unit(unit, |x| long(x.rts.mTileX)).unwrap_or(0),
        EE_UNITS_CU_TILE_Y => with_unit(unit, |x| long(x.rts.mTileY)).unwrap_or(0),
        EE_UNITS_CU_DUMP_TILE => {
            with_unit(unit, |x| long(if b == 0 { x.rts.mTileX } else { x.rts.mTileY })).unwrap_or(0)
        }
        EE_UNITS_CU_DUMP_COLLISION_TILE => {
            with_unit(unit, |x| long(if b == 0 { x.complex.mCollisionTile.mX } else { x.complex.mCollisionTile.mY }))
                .unwrap_or(0)
        }
        EE_UNITS_CU_RESET_COLLISION_TILE_X => {
            with_unit_mut(unit, |x| x.complex.mCollisionTile.mX = -10000);
            0
        }
        EE_UNITS_CU_RESET_COLLISION_TILE_Y => {
            with_unit_mut(unit, |x| x.complex.mCollisionTile.mY = -10000);
            0
        }
        EE_UNITS_CU_COLLISION_STATE => with_unit(unit, |x| i64::from(x.complex.mCollisionState)).unwrap_or(0),
        EE_UNITS_CU_TILE | EE_UNITS_CU_TILE_POINTER => u.tile() as i64,
        // units round 15: a goal's kind (its Rust record), the parts' arrays handed over
        EE_UNITS_CU_GOAL_KIND_OF => i64::from(crate::units::goal_obj::goal_kind_at(a as usize)),
        // units round 16: a tech node's and its data's members, a model's (graphic object's) frames by state
        EE_UNITS_CU_NODE_MAKES_UNIT => i64::from(rec::with_node_data(a, |d| d.fields.mMakesUnit).unwrap_or(false)),
        EE_UNITS_CU_NODE_UNIT_CLASS | EE_UNITS_CU_NODE_CLASS_INDEX => {
            long(rec::with_node_data(a, |d| d.fields.mUnitClass).unwrap_or(0))
        }
        EE_UNITS_CU_NODE_KIND => long(rec::with_node_data(a, |d| d.fields.mKind).unwrap_or(0)),
        EE_UNITS_CU_NODE_ALLOWED => i64::from(rec::update_node(a, |n| n.mIsAllowed)),
        EE_UNITS_CU_SET_NODE_ALLOWED => {
            rec::update_node(a, |n| n.mIsAllowed = b != 0);
            0
        }
        // units round 15 (fork D): the cases that were one call of a Rust body
        EE_UNITS_CU_S_SET_HOLDER_OF => body(EE_UNITS_CU_DO_SET_HOLDER, a, unit as i64, 0, 0),
        EE_UNITS_CU_CONTAINER_RELEASE => {
            let cont = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mContainer))
            });
            body(EE_UNITS_CU_DO_RELEASE_CARGO, cont, unit as i64, 0, 0)
        }
        EE_UNITS_CU_CONTACT_REMOVE_THIS => {
            body(EE_UNITS_CU_DO_REMOVE_CONTACT_UNIT, crate::world::unit::contact_cursor::data(a), unit as i64, 0, 0)
        }
        EE_UNITS_CU_REPLACE_CARGO_WITH_THIS => body(EE_UNITS_CU_DO_REPLACE_CARGO, a, b as u64 as i64, unit as i64, 0),
        EE_UNITS_CUM_QUEUE_UNCAPTURED => {
            body(EE_UNITS_CU_DO_QUEUE_RESEARCH, unit, b as i32 as i64, i64::from(c != 0), 0)
        }
        EE_UNITS_CU_CREATE_DEATH_UNIT => {
            crate::units::uc_body::game::ee_units_uc_body(
                crate::units::uc_body::EE_UNITS_UC_DO_CREATE_DEATH_UNIT,
                pm(rec::unit_class_handle(unit)),
                pm(unit),
            );
            0
        }
        EE_UNITS_CU_CARGO_ADDED | EE_UNITS_CU_CARGO_REMOVED | EE_UNITS_CU_CARGO_UNLOADED => {
            use crate::units::cls_dispatch::*;
            let (row, flag) = match op {
                EE_UNITS_CU_CARGO_ADDED => (EE_UNITS_BODY_CARGO_ADDED, i64::from(b != 0)),
                EE_UNITS_CU_CARGO_REMOVED => (EE_UNITS_BODY_CARGO_REMOVED, 0),
                _ => (EE_UNITS_BODY_CARGO_UNLOADED, 0),
            };
            crate::units::uck_dispatch::game::run_dispatch(
                row,
                (rec::unit_class_handle(unit), unit),
                (a, flag, 0),
                None,
            );
            0
        }
        EE_UNITS_CU_TURRET_ANGLES_ASSIGN => {
            let angles = SCRATCH_TURRETS.with_borrow_mut(std::mem::take);
            with_unit_mut(unit, |x| x.complex.mTurretAngles = angles);
            0
        }
        EE_UNITS_CU_ORBITALS_ASSIGN => {
            let orbs = SCRATCH_ORBITALS.with_borrow_mut(std::mem::take);
            with_unit_mut(unit, |x| x.complex.mOrbitals = orbs);
            0
        }
        EE_UNITS_CU_WHEELS_ASSIGN => {
            let wheels = SCRATCH_WHEELS.with_borrow_mut(std::mem::take);
            with_unit_mut(unit, |x| x.complex.mWheels = wheels);
            0
        }
        EE_UNITS_CU_GOAL_IS_BUILD => i64::from(u.goal_kind() == Some(CU_VIEW_GOAL_BUILD_REPAIR)),
        EE_UNITS_CU_HAS_GOAL_STATE => with_unit(unit, |x| i64::from(x.complex.mGoalState.is_some())).unwrap_or(0),
        EE_UNITS_CU_GOAL_KIND => i64::from(u.goal_kind()?),
        EE_UNITS_CU_CLEAR_SHIFT_QUEUED => {
            with_unit_mut(unit, |x| x.complex.mHasShiftQueuedBuild = false);
            0
        }
        EE_UNITS_CU_SET_WATER_STATE => {
            with_unit_mut(unit, |x| x.complex.mWaterState = b as i32);
            0
        }
        EE_UNITS_CU_CLEAR_TURRET_ANGLES
        | EE_UNITS_CUM_TURRETS_NULL
        | EE_UNITS_CUM_TURRETS_DELETE
        | EE_UNITS_CU_DELETE_TURRET_ANGLES => {
            with_unit_mut(unit, |x| x.complex.mTurretAngles.clear());
            0
        }
        EE_UNITS_CUM_TURRETS_NEW => {
            with_unit_mut(unit, |x| x.complex.mTurretAngles = vec![0.0; b as u32 as usize]);
            0
        }
        EE_UNITS_CU_SCRATCH_ANGLES_NEW => {
            SCRATCH_TURRETS.with_borrow_mut(|v| {
                v.clear();
                v.resize(b as usize, 0.0);
            });
            0
        }
        EE_UNITS_CU_SCRATCH_ANGLE_COPY => {
            let keep = (b as u32) < (c as u32);
            let val = if keep {
                with_unit(unit, |x| x.complex.mTurretAngles.get(b as usize).copied().unwrap_or(0.0)).unwrap_or(0.0)
            } else {
                0.0
            };
            SCRATCH_TURRETS.with_borrow_mut(|v| v[b as usize] = val);
            0
        }
        EE_UNITS_CUM_TURRET_ZERO => {
            with_unit_mut(unit, |x| x.complex.mTurretAngles[b as u32 as usize] = 0.0);
            0
        }
        EE_UNITS_CU_SET_ORBITAL_COUNT | EE_UNITS_CU_SET_NUM_ORBITALS => {
            with_unit_mut(unit, |x| x.complex.mNumOrbitals = b as u32);
            0
        }
        EE_UNITS_CU_ZERO_NUM_ORBITALS => {
            with_unit_mut(unit, |x| x.complex.mNumOrbitals = 0);
            0
        }
        EE_UNITS_CU_NUM_ORBITALS => with_unit(unit, |x| ulong(x.complex.mNumOrbitals)).unwrap_or(0),
        EE_UNITS_CU_CLEAR_ORBITALS | EE_UNITS_CU_DELETE_ORBITALS => {
            with_unit_mut(unit, |x| x.complex.mOrbitals.clear());
            0
        }
        EE_UNITS_CU_DELETE_ORBITAL | EE_UNITS_CU_DELETE_WHEEL => 0,
        EE_UNITS_CU_NEW_ORBITALS => {
            with_unit_mut(unit, |x| {
                let n = x.complex.mNumOrbitals as usize;
                x.complex.mOrbitals = vec![EeUnitsOrbital::default(); n];
            });
            0
        }
        EE_UNITS_CU_SCRATCH_ORBITALS_NEW => {
            SCRATCH_ORBITALS.with_borrow_mut(|v| {
                v.clear();
                v.resize(b as usize, EeUnitsOrbital::default());
            });
            0
        }
        EE_UNITS_CU_SET_WHEEL_COUNT | EE_UNITS_CU_SET_NUM_WHEELS => {
            with_unit_mut(unit, |x| x.complex.mNumWheels = b as u32);
            0
        }
        EE_UNITS_CU_ZERO_NUM_WHEELS => {
            with_unit_mut(unit, |x| x.complex.mNumWheels = 0);
            0
        }
        EE_UNITS_CU_NUM_WHEELS => with_unit(unit, |x| ulong(x.complex.mNumWheels)).unwrap_or(0),
        EE_UNITS_CU_CLEAR_WHEELS | EE_UNITS_CU_DELETE_WHEELS => {
            with_unit_mut(unit, |x| x.complex.mWheels.clear());
            0
        }
        EE_UNITS_CU_NEW_WHEELS => {
            with_unit_mut(unit, |x| {
                let n = x.complex.mNumWheels as usize;
                x.complex.mWheels = vec![EeUnitsWheel::default(); n];
            });
            0
        }
        EE_UNITS_CU_SCRATCH_WHEELS_NEW => {
            SCRATCH_WHEELS.with_borrow_mut(|v| {
                v.clear();
                v.resize(b as usize, EeUnitsWheel::default());
            });
            0
        }
        EE_UNITS_CU_DISABLED => with_unit(unit, |x| i64::from(x.complex.mIsDisabled)).unwrap_or(0),
        EE_UNITS_CU_SET_DISABLED_FIELD => {
            with_unit_mut(unit, |x| x.complex.mIsDisabled = b != 0);
            0
        }
        EE_UNITS_CU_SET_DISABLED_REASON => {
            with_unit_mut(unit, |x| x.complex.mDisabledReason = b as i32 as u32);
            0
        }
        EE_UNITS_CU_IS_CLOAKED => with_unit(unit, |x| i64::from(x.complex.mCloaked > 0)).unwrap_or(0),
        EE_UNITS_CU_CLOAKED => with_unit(unit, |x| ulong(x.complex.mCloaked)).unwrap_or(0),
        EE_UNITS_CU_CLEAR_CLOAKED_TIME => {
            with_unit_mut(unit, |x| x.complex.mCloaked = 0);
            0
        }
        EE_UNITS_CU_CLOAKABLE => with_unit(unit, |x| i64::from(x.complex.mIsCloakable)).unwrap_or(0),
        EE_UNITS_CU_CLOAKED_FIELD => with_unit(unit, |x| i64::from(x.complex.mIsCloaked)).unwrap_or(0),
        EE_UNITS_CU_CLEAR_CLOAKABLE => {
            with_unit_mut(unit, |x| x.complex.mIsCloakable = false);
            0
        }
        EE_UNITS_CU_CLEAR_CLOAKED => {
            with_unit_mut(unit, |x| x.complex.mIsCloaked = false);
            0
        }
        EE_UNITS_CU_SET_CAMOUFLAGE_TIMER => {
            with_unit_mut(unit, |x| x.complex.mCamouflageTimer = b as u32);
            0
        }
        EE_UNITS_CU_SET_U32C => {
            with_unit_mut(unit, |x| x.complex.mU32C = b as u32);
            0
        }
        EE_UNITS_CU_GATHERED => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mGatheredResource))
        }) as i64,
        EE_UNITS_CU_GATHERED_VALID => i64::from(rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|u| u.complex.mGatheredResource)
                .and_then(|id| units.get(id))
                .is_some_and(|g| g.rts.mIsValid)
        })),
        EE_UNITS_CU_SET_GATHERED_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mGatheredResource = id);
            0
        }
        EE_UNITS_CU_PREVIOUS_NEXT => rec::with_units(|units| {
            let next = units
                .get_by_handle(unit)
                .and_then(|u| u.complex.mPreviousPart)
                .and_then(|id| units.get(id))
                .and_then(|p| p.complex.mNextPart);
            units.handle_of_opt(next)
        }) as i64,
        EE_UNITS_CU_CLEAR_PREVIOUS_NEXT => {
            rec::with_units_mut(|units| {
                if let Some(pid) = units.get_by_handle(unit).and_then(|x| x.complex.mPreviousPart) {
                    if let Some(p) = units.get_mut(pid) {
                        p.complex.mNextPart = None;
                    }
                }
            });
            0
        }
        EE_UNITS_CU_SET_PREVIOUS_PART => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mPreviousPart = id);
            0
        }
        EE_UNITS_CU_SET_PREVIOUS_NEXT_THIS => {
            rec::with_units_mut(|units| {
                let self_id = units.id_of_handle(unit);
                if let Some(pid) = self_id.and_then(|id| units.get(id)).and_then(|x| x.complex.mPreviousPart) {
                    if let Some(p) = units.get_mut(pid) {
                        p.complex.mNextPart = self_id;
                    }
                }
            });
            0
        }
        EE_UNITS_CU_HAS_CLASS => with_unit(unit, |x| i64::from(x.unit.mUnitClass.is_some())).unwrap_or(0),
        EE_UNITS_CU_IS_LOCKED => with_unit(unit, |x| i64::from(x.complex.mIsLocked)).unwrap_or(0),
        EE_UNITS_CU_IS_COLLIDABLE => with_unit(unit, |x| i64::from(x.complex.mIsCollidable != 0)).unwrap_or(0),
        EE_UNITS_CU_GROWTH => with_unit(unit, |x| bits(x.complex.mGrowth)).unwrap_or(0),
        EE_UNITS_CU_SET_GROWTH => {
            with_unit_mut(unit, |x| x.complex.mGrowth = float(b));
            0
        }
        EE_UNITS_CU_COLLISION_RADIUS => with_unit(unit, |x| bits(x.complex.mCollisionRadius)).unwrap_or(0),
        EE_UNITS_CU_SET_COLLISION_RADIUS => {
            with_unit_mut(unit, |x| x.complex.mCollisionRadius = float(b));
            0
        }
        EE_UNITS_CU_ZERO_NUM_AREA_EFFECTS => {
            with_unit_mut(unit, |x| x.complex.mNumAreaEffects = 0);
            0
        }
        EE_UNITS_CU_COUNT_AREA_EFFECT => {
            with_unit_mut(unit, |x| x.complex.mNumAreaEffects = x.complex.mNumAreaEffects.wrapping_add(1));
            0
        }
        EE_UNITS_CU_IS_DELETABLE => with_unit(unit, |x| i64::from(x.complex.mIsDeletable)).unwrap_or(0),
        EE_UNITS_CU_BLOCKING_UNIT => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mBlockingUnit))
        }) as i64,
        EE_UNITS_CU_SET_BLOCKING_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mBlockingUnit = id);
            0
        }
        EE_UNITS_CU_LAST_RESOURCE => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mLastResource))
        }) as i64,
        EE_UNITS_CU_SET_LAST_RESOURCE_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mLastResource = id);
            0
        }
        EE_UNITS_CU_SET_HOLDER_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mHolder = id);
            0
        }
        EE_UNITS_CU_SET_MINE_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mMine = id);
            0
        }
        EE_UNITS_CU_SET_HOME_BASE_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mHomeBase = id);
            0
        }
        EE_UNITS_CU_BEHAVIOR => {
            with_unit(unit, |x| crate::world::unit_fields::behavior_handle(x.complex.mBehavior) as i64).unwrap_or(0)
        }
        EE_UNITS_CU_SET_BEHAVIOR => {
            let beh = crate::world::unit_fields::behavior_id_from_handle(a);
            with_unit_mut(unit, |x| x.complex.mBehavior = beh);
            0
        }
        EE_UNITS_CU_CLEAR_FIELD => {
            with_unit_mut(unit, |x| {
                let cx = &mut x.complex;
                match b {
                    EE_UNITS_CU_FIELD_LAUNCHER_CLASS => cx.mLauncherClass = None,
                    EE_UNITS_CU_FIELD_OWNER => cx.mOwner = None,
                    EE_UNITS_CU_FIELD_ACTIVE_GROUP => cx.mActiveGroup = None,
                    EE_UNITS_CU_FIELD_PREVIOUS_PART => cx.mPreviousPart = None,
                    EE_UNITS_CU_FIELD_NEXT_PART => cx.mNextPart = None,
                    EE_UNITS_CU_FIELD_HOME_BASE => cx.mHomeBase = None,
                    EE_UNITS_CU_FIELD_CONTAINER => cx.mContainer = None,
                    EE_UNITS_CU_FIELD_SOUND => cx.mSound = None,
                    EE_UNITS_CU_FIELD_ACTIVE_GOAL => cx.mActiveGoal = None,
                    EE_UNITS_CU_FIELD_GOAL_STATE => cx.mGoalState = None,
                    EE_UNITS_CU_FIELD_BLOCKING_UNIT => cx.mBlockingUnit = None,
                    EE_UNITS_CU_FIELD_PATROL_GROUP => cx.mPatrolGroup = None,
                    EE_UNITS_CU_FIELD_TURRET_ANGLES => cx.mTurretAngles.clear(),
                    EE_UNITS_CU_FIELD_ORBITALS => cx.mOrbitals.clear(),
                    EE_UNITS_CU_FIELD_WHEELS => cx.mWheels.clear(),
                    EE_UNITS_CU_FIELD_GATHERED_RESOURCE => cx.mGatheredResource = None,
                    EE_UNITS_CU_FIELD_LAST_RESOURCE => cx.mLastResource = None,
                    EE_UNITS_CU_FIELD_COMMAND => cx.mCommand = None,
                    EE_UNITS_CU_FIELD_LAST_ATTACKER => cx.mLastAttacker = None,
                    EE_UNITS_CU_FIELD_MINE => cx.mMine = None,
                    EE_UNITS_CU_FIELD_HERD => cx.mHerd = None,
                    EE_UNITS_CU_FIELD_HOLDER => cx.mHolder = None,
                    _ => {}
                }
            });
            0
        }
        // the Rust calls the C++ statements forwarded to
        EE_UNITS_CU_T_IN_REACH => i64::from(crate::combat::cg_query::cgq_in_reach(unit, a)),
        EE_UNITS_CU_T_READ_ENTER => i64::from(crate::combat::cg_query::ee_combat_host_read_enter(0)),
        EE_UNITS_CU_T_READ_LEAVE => {
            crate::combat::cg_query::ee_combat_host_read_leave(0);
            0
        }
        EE_UNITS_CU_PATROL_REMOVE => {
            let pg = with_unit(unit, |x| x.complex.mPatrolGroup.map_or(0, PatrolGroupId::to_raw)).unwrap_or(0);
            crate::units::patrol_group::game_remove(pg, unit);
            0
        }
        EE_UNITS_CU_PATROL_DEREFERENCE => {
            let pg = with_unit(unit, |x| x.complex.mPatrolGroup.map_or(0, PatrolGroupId::to_raw)).unwrap_or(0);
            crate::units::patrol_group::game_dereference(pg);
            0
        }
        EE_UNITS_CU_PATROL_REFERENCE => {
            crate::units::patrol_group::reference(a);
            0
        }
        EE_UNITS_CU_CAN_STAND_ON => i64::from(crate::units::uu_ffi::ee_units_uu_can_stand_on(b as i32, c as i32, unit)),
        EE_UNITS_CU_CLOAKED_ENEMY => {
            i64::from(crate::units::uu_ffi::ee_units_uu_cloaked_enemy(unit, current_player()?))
        }
        EE_UNITS_CU_S_NOT_CURRENT_PLAYER => i64::from(current_player()? != u.player()),
        EE_UNITS_CU_CURRENT_PLAYER => current_player()? as i64,
        EE_UNITS_CU_NUM_PLAYERS => crate::units::goal_obj::with_world_read(|t| {
            crate::world::WorldView::global(t).map_or(0, |w| ulong(w.rts().get().mNumPlayers))
        }),
        EE_UNITS_CU_PLAYER_AT => world_player(Some(u64::from(b as u16)).filter(|&i| i < 17)?) as i64,
        EE_UNITS_CUM_SCALE_OF => {
            f[0] = o.complex().scale();
            0
        }
        // the members that are one Rust call (ee/EEUnit.h's inline forwarders), as the C++ statement made it
        EE_UNITS_CU_START_ACTION => body(EE_UNITS_CU_DO_START_ACTION, unit, b as i32 as i64, 0, 0),
        EE_UNITS_CU_UNIT_START_ACTION => body(EE_UNITS_CU_DO_START_ACTION, a, b as i32 as i64, 0, 0),
        EE_UNITS_CU_PLAY_EFFECT => body(EE_UNITS_CU_DO_PLAY_EFFECT, unit, b as i32 as i64, 0, 0),
        EE_UNITS_CU_CLEAR_GOALS => body(EE_UNITS_CU_DO_CLEAR_GOALS, unit, 0, 0, 0),
        EE_UNITS_CU_UPDATE_JIT => body(EE_UNITS_CU_DO_UPDATE_JIT, unit, 0, 0, 0),
        EE_UNITS_CU_KILL_CARGO => body(EE_UNITS_CU_DO_KILL_CARGO, unit, 0, 0, 0),
        EE_UNITS_CU_CANCEL_QUEUED_PRODUCTION => body(EE_UNITS_CU_DO_CANCEL_QUEUED_PRODUCTION, unit, 0, 0, 0),
        EE_UNITS_CU_RELEASE_FIRE_EFFECT => body(EE_UNITS_CU_DO_RELEASE_FIRE_EFFECT, unit, 0, 0, 0),
        EE_UNITS_CU_RELEASE_CONVERSION_EFFECT => body(EE_UNITS_CU_DO_RELEASE_CONVERSION_EFFECT, unit, 0, 0, 0),
        EE_UNITS_CU_UPDATE_CAMOUFLAGE => body(EE_UNITS_CU_DO_UPDATE_CAMOUFLAGE, unit, b as i32 as i64, 0, 0),
        EE_UNITS_CU_UPDATE_CAMOUFLAGE_COMMAND => {
            body(EE_UNITS_CU_DO_UPDATE_CAMOUFLAGE, unit, u.command_type() as i32 as i64, 0, 0)
        }
        EE_UNITS_CU_CLEAR_GATHERED | EE_UNITS_CU_CLEAR_GATHERED_RESOURCE => {
            body(EE_UNITS_CU_DO_SET_GATHERED_RESOURCE, unit, 0, 0, 0)
        }
        EE_UNITS_CU_LINK_PART_TO => body(EE_UNITS_CU_DO_LINK_PART, unit, a as i64, 0, 0),
        EE_UNITS_CU_ADD_BUILD_TARGET_UNIT => body(EE_UNITS_CU_DO_ADD_BUILD_TARGET, unit, a as i64, 0, 0),
        EE_UNITS_CU_RELEASE_CARGO => body(EE_UNITS_CU_DO_RELEASE_CARGO, unit, a as i64, 0, 0),
        EE_UNITS_CU_TAKE_OFF_MAP => body(EE_UNITS_CU_DO_TAKE_OFF_MAP, a, 0, 0, 0),
        EE_UNITS_CU_ADD_CONTACT => body(EE_UNITS_CU_DO_ADD_CONTACT, a, b, 0, 0),
        EE_UNITS_CU_CLEAR_GOAL_QUEUE | EE_UNITS_CU_S_CLEAR_GOAL_QUEUE => {
            body(EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, unit, b as u32 as i64, 0, 0)
        }
        EE_UNITS_CU_PAY_INSURANCE => body(EE_UNITS_CU_DO_PAY_INSURANCE, unit, i64::from(b as u32), 0, 0),
        EE_UNITS_CU_T_MOVE_TO_LOCATION => {
            body(EE_UNITS_CU_DO_MOVE_TO_LOCATION, unit, bits(f[0]), bits(f[1]), i64::from(b != 0))
        }
        EE_UNITS_CU_SET_ANIMATION_STATE => body(EE_UNITS_CU_DO_SET_ANIMATION, unit, b as i32 as i64, -1, 0),
        EE_UNITS_CU_COPY_ANIMATION => {
            let anim = with_unit(a, |x| x.complex.mAnimation as i32 as i64).unwrap_or(0);
            body(EE_UNITS_CU_DO_SET_ANIMATION, unit, anim, -1, 0)
        }
        EE_UNITS_CU_UPDATE_WATER_STATE_OFF => body(EE_UNITS_CU_DO_UPDATE_WATER_STATE, unit, 0, 0, 0),
        EE_UNITS_CU_SET_HIT_POINTS => {
            crate::units::eu_body::game::ee_units_eu_body(
                EE_UNITS_EU_DO_SET_HIT_POINTS,
                unit as usize as _,
                b as i32 as i64,
                0,
                0,
            );
            0
        }
        EE_UNITS_CU_MOVE_TO | EE_UNITS_CU_MOVE_TO_UPDATE => {
            let update = op == EE_UNITS_CU_MOVE_TO_UPDATE && a != 0;
            crate::units::eu_body::game::ee_units_eu_body(
                EE_UNITS_EU_DO_MOVE_TO,
                unit as usize as _,
                b as i32 as i64,
                c as i32 as i64,
                i64::from(update),
            );
            0
        }
        EE_UNITS_CU_CLEAR_HOLDER => {
            crate::units::u12a_small::game::ee_units_cu_tiny(
                EE_UNITS_CU_T_DO_CLEAR_HOLDER,
                unit as usize as _,
                std::ptr::null_mut(),
                0,
                0,
                0.0,
                0.0,
                0.0,
            );
            0
        }
        EE_UNITS_CU_HELD_CLEAR_HOLDER => {
            let held = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mHeldUnits[b as usize]))
            });
            crate::units::u12a_small::game::ee_units_cu_tiny(
                EE_UNITS_CU_T_DO_CLEAR_HOLDER,
                held as usize as _,
                std::ptr::null_mut(),
                0,
                0,
                0.0,
                0.0,
                0.0,
            );
            0
        }
        EE_UNITS_CU_SET_OWNER => {
            crate::units::u12a_small::game::ee_units_cu_tiny(
                EE_UNITS_CU_T_DO_SET_OWNER,
                unit as usize as _,
                a as usize as _,
                0,
                0,
                0.0,
                0.0,
                0.0,
            );
            0
        }
        EE_UNITS_CU_CLEAR_GARRISON => {
            with_unit_mut(unit, |x| crate::units::u12a_small::clear_garrison(&mut x.complex));
            0
        }
        EE_UNITS_CU_CLEAR_COLLISION => {
            with_unit_mut(unit, |x| crate::units::u12a_small::clear_collision_state(&mut x.complex));
            0
        }
        EE_UNITS_CU_RELEASE_HEAL_EFFECT => {
            crate::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_RELEASE_HEAL_EFFECT,
                unit as usize as _,
                std::ptr::null_mut(),
                0,
            );
            0
        }
        EE_UNITS_CU_RELEASE_SOUND => {
            crate::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_RELEASE_SOUND,
                unit as usize as _,
                std::ptr::null_mut(),
                0,
            );
            0
        }
        EE_UNITS_CU_COPY_SOUND => {
            let sound = with_unit(a, |x| crate::ids::SoundInstanceHandle::opt_raw(x.complex.mSound)).unwrap_or(0);
            crate::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_SET_SOUND,
                unit as usize as _,
                sound as _,
                0,
            );
            0
        }
        EE_UNITS_CU_SET_ANIMATION_FRAME => {
            crate::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_SET_ANIMATION_FRAME,
                unit as usize as _,
                std::ptr::null_mut(),
                b as u32 as i64,
            );
            0
        }
        EE_UNITS_CU_COPY_ANIMATION_FRAME => {
            crate::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_SET_ANIMATION_FRAME,
                unit as usize as _,
                std::ptr::null_mut(),
                ulong(o.frame()),
            );
            0
        }
        EE_UNITS_CU_DROP_PATH => {
            crate::units::waypoints::ee_units_waypoints_drop(unit);
            0
        }
        EE_UNITS_CU_DROP_FINISHED_GOALS => {
            goals::ee_units_unit_drop_finished_goals(unit, false);
            0
        }
        EE_UNITS_CU_STOP => {
            with_unit_mut(unit, |x| crate::units::cu_inline::ee_units_cu_set_velocity(&x.unit, &mut x.complex, 0.0));
            0
        }
        EE_UNITS_CU_SET_PRODUCTION_TIME_FIELD => {
            with_unit_mut(unit, |x| x.complex.mProductionTime = b as i32);
            0
        }
        EE_UNITS_CU_SET_RELOAD_TIMER => {
            with_unit_mut(unit, |x| x.complex.mReloadTimer = b as i32);
            0
        }
        EE_UNITS_CU_SET_TINTED => {
            with_unit_mut(unit, |x| x.complex.mIsTinted = b != 0);
            0
        }
        EE_UNITS_CU_CLEAR_TINT => {
            with_unit_mut(unit, |x| x.complex.mIsTinted = false);
            0
        }
        EE_UNITS_CU_UNIT_DISABLED_UNPROTECTED => i64::from(disabled_unprotected(o)),
        EE_UNITS_CU_IS_AIR_CATEGORY => with_the_class(|cls| {
            i64::from(matches!(cls.fields.mCategory, CU_VIEW_CATEGORY_SUBMERGED_NAVAL | CU_VIEW_CATEGORY_SEA_ANIMAL))
        }),
        EE_UNITS_CU_IS_TRANSPORT => {
            i64::from(crate::units::uc_is::ee_units_uc_is(rec::unit_class_handle(unit), EE_UNITS_UC_IS_TRANSPORT))
        }
        EE_UNITS_CU_IS_AIR_BASE => {
            i64::from(crate::units::uc_is::ee_units_uc_is(rec::unit_class_handle(unit), EE_UNITS_UC_IS_AIR_BASE))
        }
        // the held units, the cargo and the contacts (a vector's elements, the contact list's nodes)
        EE_UNITS_CU_HELD_COUNT => with_unit(unit, |x| x.complex.mHeldUnits.len() as i64).unwrap_or(0),
        EE_UNITS_CU_HELD_FIND => rec::with_units(|units| {
            let target = if a == 0 { None } else { units.id_of_handle(a) };
            units
                .get_by_handle(unit)
                .and_then(|x| x.complex.mHeldUnits.iter().position(|&h| h == target))
                .map_or(-1, |i| i as i64)
        }),
        // units round 18: the held units, unit variables and bounded path tiles are Rust-owned arrays
        EE_UNITS_CU_S_HELD_PUSH => {
            rec::with_units_mut(|units| {
                let target = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(x) = units.get_by_handle_mut(unit) {
                    x.complex.mHeldUnits.push(target);
                }
            });
            0
        }
        // units round 22 (G2: was the C++'s std::sort): MSVC's order of the held units by growth, ties included
        EE_UNITS_CU_S_HELD_SORT => {
            rec::with_units_mut(|units| {
                let Some(id) = units.id_of_handle(unit) else { return };
                let Some(mut held) = units.get_mut(id).map(|x| std::mem::take(&mut x.complex.mHeldUnits)) else {
                    return;
                };
                crate::units::msvc_sort::sort_by(&mut held, |x, y| {
                    let gx = x.and_then(|i| units.get(i)).map_or(0.0, |u| u.complex.mGrowth);
                    let gy = y.and_then(|i| units.get(i)).map_or(0.0, |u| u.complex.mGrowth);
                    gx < gy
                });
                if let Some(x) = units.get_mut(id) {
                    x.complex.mHeldUnits = held;
                }
            });
            0
        }
        EE_UNITS_CU_HELD_ERASE => {
            with_unit_mut(unit, |x| {
                x.complex.mHeldUnits.remove(b as usize);
            });
            0
        }
        EE_UNITS_CU_HELD_DEREFERENCE => {
            let held = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mHeldUnits[b as usize]))
            });
            crate::units::cu_fwd_view::unit_dereference(held);
            0
        }
        EE_UNITS_CU_HELD_CLEAR => {
            with_unit_mut(unit, |x| x.complex.mHeldUnits.clear());
            0
        }
        EE_UNITS_CU_COPY_UNIT_VARIABLES => {
            if let Some(src) = with_unit(a, |x| x.complex.mUnitVariables.clone()) {
                with_unit_mut(unit, |x| x.complex.mUnitVariables = src);
            }
            0
        }
        EE_UNITS_CU_RESET_UNIT_VARIABLES => {
            with_unit_mut(unit, |x| x.complex.mUnitVariables.clear());
            0
        }
        EE_UNITS_CU_RESIZE_UNIT_VARIABLES => {
            with_unit_mut(unit, |x| x.complex.mUnitVariables.resize(3, 0));
            0
        }
        // the citizen's build targets (a Rust-owned array; was a deque)
        EE_UNITS_CU_BUILD_TARGET_COUNT => with_unit(unit, |x| x.complex.mCitizenBuildQueue.len() as i64).unwrap_or(0),
        EE_UNITS_CU_CITIZEN_AT => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCitizenBuildQueue[b as usize]))
        }) as i64,
        EE_UNITS_CU_CITIZEN_FRONT => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCitizenBuildQueue[0]))
        }) as i64,
        EE_UNITS_CU_BUILD_TARGET_DEREFERENCE => {
            let target = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCitizenBuildQueue[b as usize]))
            });
            crate::units::cu_fwd_view::unit_dereference(target);
            0
        }
        EE_UNITS_CU_CITIZEN_FRONT_DEREFERENCE => {
            let target = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCitizenBuildQueue[0]))
            });
            crate::units::cu_fwd_view::unit_dereference(target);
            0
        }
        EE_UNITS_CU_BUILD_TARGETS_CLEAR | EE_UNITS_CU_RESET_CITIZEN_QUEUE => {
            with_unit_mut(unit, |x| x.complex.mCitizenBuildQueue.clear());
            0
        }
        EE_UNITS_CU_BUILD_QUEUE_PUSH_FRONT => {
            rec::with_units_mut(|units| {
                let id = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(x) = units.get_by_handle_mut(unit) {
                    x.complex.mCitizenBuildQueue.insert(0, id);
                }
            });
            0
        }
        EE_UNITS_CU_BUILD_QUEUE_PUSH_BACK => {
            rec::with_units_mut(|units| {
                let id = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(x) = units.get_by_handle_mut(unit) {
                    x.complex.mCitizenBuildQueue.push(id);
                }
            });
            0
        }
        EE_UNITS_CU_BUILD_QUEUE_ERASE_AT => {
            with_unit_mut(unit, |x| {
                x.complex.mCitizenBuildQueue.remove(b as usize);
            });
            0
        }
        EE_UNITS_CU_CITIZEN_POP_FRONT => {
            with_unit_mut(unit, |x| {
                x.complex.mCitizenBuildQueue.remove(0);
            });
            0
        }
        EE_UNITS_CU_DUMP_QUEUE_SIZE => with_unit(unit, |x| {
            (if b == 0 { x.complex.mBuildQueue.len() } else { x.complex.mCitizenBuildQueue.len() }) as i64
        })
        .unwrap_or(0),
        EE_UNITS_CU_IGNORED_CLEAR => {
            with_unit_mut(unit, |x| x.complex.mIgnoredTargets.clear());
            0
        }
        EE_UNITS_CU_RESET_BOUNDED_PATH_TILES => {
            with_unit_mut(unit, |x| x.complex.mBoundedPathTiles.clear());
            0
        }
        EE_UNITS_CU_HELD_HOLDER_IS_THIS => i64::from(rec::with_units(|units| {
            let self_id = units.id_of_handle(unit);
            let held = self_id.and_then(|id| units.get(id)).and_then(|x| x.complex.mHeldUnits[b as usize]);
            self_id.is_some() && held.and_then(|id| units.get(id)).is_some_and(|u| u.complex.mHolder == self_id)
        })),
        EE_UNITS_CU_CARGO_SET_AT => {
            rec::with_units_mut(|units| {
                let id = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(x) = units.get_by_handle_mut(unit) {
                    x.complex.mCargo[b as usize] = id;
                }
            });
            0
        }
        EE_UNITS_CU_CARGO_PUSH => {
            rec::with_units_mut(|units| {
                let id = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(x) = units.get_by_handle_mut(unit) {
                    x.complex.mCargo.push(id);
                }
            });
            0
        }
        EE_UNITS_CU_CARGO_ERASE_AT => {
            with_unit_mut(unit, |x| {
                x.complex.mCargo.remove(b as usize);
            });
            0
        }
        EE_UNITS_CU_CARGO_DEREFERENCE_AT => {
            let cargo = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCargo[b as usize]))
            });
            crate::units::cu_fwd_view::unit_dereference(cargo);
            0
        }
        // the build queue (units round 18: a Rust-owned array); an entry's flag is the C++ bool's 0 or 1
        EE_UNITS_CU_QUEUE_POP_FRONT => {
            with_unit_mut(unit, |x| {
                x.complex.mBuildQueue.remove(0);
            });
            0
        }
        EE_UNITS_CU_QUEUE_POP_BACK => {
            with_unit_mut(unit, |x| {
                let n = x.complex.mBuildQueue.len();
                x.complex.mBuildQueue.remove(n - 1);
            });
            0
        }
        EE_UNITS_CU_QUEUE_CLEAR | EE_UNITS_CU_RESET_BUILD_QUEUE => {
            with_unit_mut(unit, |x| x.complex.mBuildQueue.clear());
            0
        }
        EE_UNITS_CU_QUEUE_PUSH_BACK => {
            with_unit_mut(unit, |x| x.complex.mBuildQueue.push(production_entry(b, c)));
            0
        }
        EE_UNITS_CU_QUEUE_PUSH_FRONT => {
            with_unit_mut(unit, |x| x.complex.mBuildQueue.insert(0, production_entry(b, c)));
            0
        }
        EE_UNITS_CU_QUEUE_ERASE_AT => {
            with_unit_mut(unit, |x| {
                x.complex.mBuildQueue.remove(b as usize);
            });
            0
        }
        EE_UNITS_CU_COPY_BUILD_QUEUE => {
            if let Some(src) = with_unit(a, |x| x.complex.mBuildQueue.clone()) {
                with_unit_mut(unit, |x| x.complex.mBuildQueue = src);
            }
            0
        }
        EE_UNITS_CU_RESET_CARGO => {
            with_unit_mut(unit, |x| x.complex.mCargo.clear());
            0
        }
        EE_UNITS_CU_CONTACTS_HEAD => crate::world::unit::contact_cursor::first_of(unit) as i64,
        EE_UNITS_CU_CONTACT_NEXT => crate::world::unit::contact_cursor::next(a) as i64,
        EE_UNITS_CU_CONTACTS_FIND | EE_UNITS_CU_CONTACT_MISSING => {
            let found = with_unit(unit, |u| u.has_contact(a)).unwrap_or(false);
            if op == EE_UNITS_CU_CONTACT_MISSING {
                i64::from(!found)
            } else if found {
                a as i64
            } else {
                0
            }
        }
        EE_UNITS_CU_CLASS_TABLE => crate::world::game_hooks::with_world(|w| {
            u16::try_from(b as i32)
                .ok()
                .and_then(|i| w.class(crate::ids::ClassId::new(i)))
                .map_or(0, |k| k.as_handle() as i64)
        }),
        // the map's tiles (the units on one: snapshot cursor over `Tile::units`)
        EE_UNITS_CU_MAP_TILE => map_tile(b, c),
        EE_UNITS_CU_TILE_TERRAIN => rec::with_tile_mut(a, |t| i64::from(t.terrain_type())).unwrap_or(0),
        EE_UNITS_CU_TILE_LEVEL => rec::with_tile_mut(a, |t| i64::from(t.ai_value())).unwrap_or(0),
        EE_UNITS_CU_TILE_FIRST_NODE => {
            rec::with_tile_mut(a, |t| crate::world::map::tile_cursor::first(t) as i64).unwrap_or(0)
        }
        EE_UNITS_CU_NODE_NEXT => crate::world::map::tile_cursor::next(a) as i64,
        EE_UNITS_CU_NODE_COMPLEX => U(crate::world::map::tile_cursor::unit(a)).complex().0 as i64,
        EE_UNITS_CU_GAME_TIME => game_time(),
        // the goal queues (Rust's: goals.rs; past the queues the C++ indexed unchecked)
        EE_UNITS_CU_S_NUM_GOAL_QUEUES | EE_UNITS_CU_GOAL_QUEUE_COUNT => goals::unit_queues(unit).len() as i64,
        EE_UNITS_CU_UNIT_GOAL_QUEUE_COUNT => goals::unit_queues(a).len() as i64,
        EE_UNITS_CU_FIRST_QUEUE_LEN => goals::queue_len(unit, 0)? as i64,
        EE_UNITS_CU_QUEUE_GOAL_COUNT => goals::queue_len(unit, b as usize)? as i64,
        EE_UNITS_CU_UNIT_GOAL_COUNT => goals::queue_len(a, b as usize)? as i64,
        EE_UNITS_CU_QUEUE_GOAL_AT => goal_at(unit, b, c as usize)? as i64,
        EE_UNITS_CU_UNIT_GOAL_AT => goal_at(a, b, c as usize)? as i64,
        EE_UNITS_CU_QUEUE_FRONT_GOAL => goal_at(unit, b, 0)? as i64,
        EE_UNITS_CU_GOAL_CHANGED => {
            let len = goals::queue_len(unit, b as usize)?;
            i64::from(len <= c as usize || goal_at(unit, b, c as usize)? != a)
        }
        EE_UNITS_CU_QUEUED_GOAL => goals::queued_goal(unit, b as u32 as usize) as i64,
        EE_UNITS_CU_REFRESH_GOALS => {
            goals::refresh_goals(unit);
            0
        }
        EE_UNITS_CU_REFRESH_ACTIVE_GOAL => {
            goals::refresh_active_goal(unit);
            0
        }
        EE_UNITS_CU_SET_IS_CITIZEN => {
            with_unit_mut(unit, |x| x.complex.mIsCitizen = b != 0);
            0
        }
        EE_UNITS_CUM_UNIT_ID => with_unit(unit, |x| long(x.rts.mUnitID as i32)).unwrap_or(0),
        // through the unit's mComplexUnit (GetChecksum's, the dump's)
        EE_UNITS_CU_TIMES_UPDATED => rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .map_or(0, |x| ulong(x.complex.mTimesUpdated))
        }),
        EE_UNITS_CU_HAS_ACTIVE_GROUP => i64::from(rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .is_some_and(|x| x.complex.mActiveGroup.is_some())
        })),
        EE_UNITS_CU_NO_ACTIVE_GROUP => i64::from(rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .is_none_or(|x| x.complex.mActiveGroup.is_none())
        })),
        EE_UNITS_CU_HAS_GOAL_STATE_NOW => i64::from(rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .is_some_and(|x| x.complex.mGoalState.is_some())
        })),
        EE_UNITS_CU_COMMAND_OR_ZERO => u.complex().command_type(),
        EE_UNITS_CU_CHECKSUM_LOCATION => bits(u.complex().location(match b {
            0 => 0,
            1 => 1,
            _ => 2,
        })),
        EE_UNITS_CU_HEIGHT => rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .map_or(0, |x| bits(x.complex.mHeight))
        }),
        // the unit's class
        EE_UNITS_CU_CLASS_INACTIVE => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mIsInactive)).unwrap_or(0)
        }
        EE_UNITS_CU_UNIT_TYPE | EE_UNITS_CUM_UNIT_TYPE => {
            rec::with_unit_class(unit, |_, cls| long(cls.fields.mUnitType as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_CLASS_TYPE_FIELD => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mUnitType)).unwrap_or(0),
        EE_UNITS_CU_CATEGORY => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_CU_CIRCLES => rec::with_unit_class(unit, |_, cls| {
            i64::from(matches!(cls.fields.mCategory, CU_VIEW_CATEGORY_AIRPLANE | CU_VIEW_CATEGORY_PLANET_SPACESHIP))
        })
        .unwrap_or(0),
        EE_UNITS_CU_AIR_TRAFFIC_TYPE => {
            rec::with_unit_class(unit, |_, cls| long(cls.fields.mAirTrafficType)).unwrap_or(0)
        }
        EE_UNITS_CU_HAS_DEATH_SPAWN => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.links.mDeathSpawnClass.is_some())).unwrap_or(0)
        }
        EE_UNITS_CU_HAS_REMAINS => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.links.mRemainsClass.is_some())).unwrap_or(0)
        }
        EE_UNITS_CU_PROJECTILE_CLASS => {
            let pid = rec::with_unit_class(unit, |_, cls| cls.links.mProjectileClass).flatten();
            crate::world::unit_class::class_id_to_handle(pid) as i64
        }
        EE_UNITS_CU_CLASS_BEHAVIOR => {
            rec::with_unit_class(unit, |_, cls| crate::world::unit_fields::behavior_handle(cls.links.mBehavior) as i64)
                .unwrap_or(0)
        }
        EE_UNITS_CU_IS_PROJECTILE => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mIsProjectile)).unwrap_or(0)
        }
        EE_UNITS_CU_GARRISON_CAPACITY => {
            rec::with_unit_class(unit, |_, cls| long(cls.fields.mGarrisonCapacity)).unwrap_or(0)
        }
        EE_UNITS_CU_TILE_SIZE | EE_UNITS_CUM_TILE_SIZE => {
            rec::with_unit_class(unit, |_, cls| long(cls.fields.mTileSize)).unwrap_or(0)
        }
        EE_UNITS_CU_CLASS_DOMAINS => rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mDomains)).unwrap_or(0),
        EE_UNITS_CU_WATER_KIND => rec::with_unit_class(unit, |_, cls| long(cls.fields.mWaterKind)).unwrap_or(0),
        EE_UNITS_CU_IS_WALL => rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mIsWall)).unwrap_or(0),
        EE_UNITS_CU_SHOOTS_HIGH => rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mShootsHigh)).unwrap_or(0),
        EE_UNITS_CU_BLOCKS_TILE => rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mBlocksTile)).unwrap_or(0),
        EE_UNITS_CU_IS_MELEE => rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mIsMelee)).unwrap_or(0),
        EE_UNITS_CU_INNER_SPHERE => {
            rec::with_unit_class(unit, |_, cls| bits(cls.fields.mInnerCollisionSphere)).unwrap_or(0)
        }
        EE_UNITS_CU_CLASS_INITIAL_GARRISON => {
            rec::with_unit_class(unit, |_, cls| long(cls.fields.mInitialGarrisonCount)).unwrap_or(0)
        }
        EE_UNITS_CU_CLASS_CLOAKABLE => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mIsCloakable)).unwrap_or(0)
        }
        EE_UNITS_CU_CLASS_FAMILY => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mFamily)).unwrap_or(0),
        EE_UNITS_CUM_PITCHES => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mPitchesWithTerrain)).unwrap_or(0)
        }
        EE_UNITS_CUM_ROLLS => rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mRollsWithTerrain)).unwrap_or(0),
        // `theClass` (the class `a`, else the unit's)
        EE_UNITS_CU_CLASS_WEIGHT => with_the_class(|cls| long(cls.fields.mWeight)),
        EE_UNITS_CU_CLASS_UNIT_TYPE => with_the_class(|cls| ulong(cls.fields.mUnitType)),
        EE_UNITS_CU_CLASS_TECHNOLOGY => with_the_class(|cls| long(cls.fields.mTechnology)),
        EE_UNITS_CU_DOMAINS => with_the_class(|cls| i64::from(cls.fields.mDomains)),
        EE_UNITS_CU_CLASS_CATEGORY | EE_UNITS_CU_CLASS_CATEGORY_OF => with_the_class(|cls| ulong(cls.fields.mCategory)),
        EE_UNITS_CU_CLASS_AI_KIND => with_the_class(|cls| ulong(cls.fields.mAIKind)),
        EE_UNITS_CU_CLASS_TILE_SIZE_OF => with_the_class(|cls| long(cls.fields.mTileSize)),
        EE_UNITS_CU_CLASS_SCALE => with_the_class(|cls| bits(cls.fields.mScale)),
        EE_UNITS_CU_INIT_CARGO_ROOM => {
            let cap = with_the_class(|cls| i64::from(cls.fields.mTransportCapacity)) as i32;
            with_unit_mut(unit, |x| x.complex.mCargoRoom = cap);
            0
        }
        EE_UNITS_CU_INIT_COLLISION_RADIUS => {
            let r = f32::from_bits(with_the_class(|cls| bits(cls.fields.mInnerCollisionSphere)) as u32);
            with_unit_mut(unit, |x| x.complex.mCollisionRadius = r);
            0
        }
        EE_UNITS_CU_INIT_DELETABLE => {
            let del = with_the_class(|cls| i64::from(cls.fields.mIsDeletable)) != 0;
            with_unit_mut(unit, |x| x.complex.mIsDeletable = del);
            0
        }
        // the other unit `a`'s
        EE_UNITS_CU_PART_IS_BUILT => with_unit(a, |x| i64::from(x.complex.mIsBuilt)).unwrap_or(0),
        EE_UNITS_CU_PART_SET_BUILT => {
            with_unit_mut(a, |x| x.complex.mIsBuilt = b != 0);
            0
        }
        EE_UNITS_CU_PART_AIR_TRAFFIC_TYPE => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mAirTrafficType)).unwrap_or(0)
        }
        EE_UNITS_CU_PART_UNIT_TYPE | EE_UNITS_CU_UNIT_UNIT_TYPE => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mUnitType as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_PART_PAID => {
            with_unit_mut(a, |x| x.complex.mIsPaidFor = true);
            0
        }
        EE_UNITS_CU_PART_NEXT => {
            rec::with_units(|units| units.get_by_handle(a).map_or(0, |x| units.handle_of_opt(x.complex.mNextPart)))
                as i64
        }
        EE_UNITS_CU_OTHER_COLLIDABLE => with_unit(a, |x| long(x.complex.mIsCollidable)).unwrap_or(0),
        EE_UNITS_CU_OTHER_HIT_POINTS | EE_UNITS_CU_UNIT_HIT_POINTS => {
            with_unit(a, |x| long(x.unit.mHitPoints)).unwrap_or(0)
        }
        EE_UNITS_CU_OTHER_CLASS => rec::unit_class_handle(a) as i64,
        EE_UNITS_CU_UNIT_WEIGHT | EE_UNITS_CU_UNIT_POPULATION_COST => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mWeight)).unwrap_or(0)
        }
        EE_UNITS_CU_UNIT_CONTAINER => {
            rec::with_units(|units| units.get_by_handle(a).map_or(0, |x| units.handle_of_opt(x.complex.mContainer)))
                as i64
        }
        EE_UNITS_CU_SET_CONTAINER_THIS => {
            rec::with_units_mut(|units| {
                let self_id = units.id_of_handle(unit);
                if let Some(x) = units.get_by_handle_mut(a) {
                    x.complex.mContainer = self_id;
                }
            });
            0
        }
        EE_UNITS_CU_UNIT_CLEAR_CONTAINER => {
            with_unit_mut(a, |x| x.complex.mContainer = None);
            0
        }
        EE_UNITS_CU_UNIT_PREVIOUS_PART => {
            rec::with_units(|units| units.get_by_handle(a).map_or(0, |x| units.handle_of_opt(x.complex.mPreviousPart)))
                as i64
        }
        EE_UNITS_CU_UNIT_CATEGORY => rec::with_unit_class(a, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_CU_UNIT_DOMAINS => rec::with_unit_class(a, |_, cls| i64::from(cls.fields.mDomains)).unwrap_or(0),
        EE_UNITS_CU_UNIT_CRUISE_ALTITUDE => {
            rec::with_unit_class(a, |_, cls| bits(cls.fields.mCruiseAltitude)).unwrap_or(0)
        }
        EE_UNITS_CU_UNIT_TILE_X | EE_UNITS_CUM_TILE_X_OF => with_unit(a, |x| long(x.rts.mTileX)).unwrap_or(0),
        EE_UNITS_CU_UNIT_TILE_Y | EE_UNITS_CUM_TILE_Y_OF => with_unit(a, |x| long(x.rts.mTileY)).unwrap_or(0),
        EE_UNITS_CU_UNIT_TILE => with_unit(a, |x| long(if b == 0 { x.rts.mTileX } else { x.rts.mTileY })).unwrap_or(0),
        EE_UNITS_CU_UNIT_TILE_SIZE | EE_UNITS_CUM_TILE_SIZE_OF => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mTileSize)).unwrap_or(0)
        }
        EE_UNITS_CU_UNIT_PLANET => rec::with_units(|units| {
            units
                .get_by_handle(a)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .map_or(0, |x| i64::from(x.complex.mPlanetID))
        }),
        EE_UNITS_CU_UNIT_VALID => with_unit(a, |x| i64::from(x.rts.mIsValid)).unwrap_or(0),
        EE_UNITS_CU_OTHER_OWNER => {
            rec::with_units(|units| units.get_by_handle(a).map_or(0, |x| units.handle_of_opt(x.complex.mOwner))) as i64
        }
        EE_UNITS_CU_UNIT_NUM_ORBITALS => with_unit(a, |x| ulong(x.complex.mNumOrbitals)).unwrap_or(0),
        EE_UNITS_CU_UNIT_NUM_WHEELS => with_unit(a, |x| ulong(x.complex.mNumWheels)).unwrap_or(0),
        EE_UNITS_CU_UNIT_CURRENT_RESEARCH => with_unit(a, |x| long(x.complex.mCurrentResearch)).unwrap_or(0),
        EE_UNITS_CU_SAME_UNIT_TYPE => crate::world::game_hooks::with_world(|w| {
            let cu = w.class(rec::unit_in(w, unit)?.unit.mUnitClass?)?;
            let co = w.class(rec::unit_in(w, a)?.unit.mUnitClass?)?;
            Some(i64::from(cu.fields.mUnitType == co.fields.mUnitType))
        })
        .unwrap_or(0),
        EE_UNITS_CU_SAME_TILE_SIZE => crate::world::game_hooks::with_world(|w| {
            let cu = w.class(rec::unit_in(w, unit)?.unit.mUnitClass?)?;
            let co = w.class(rec::unit_in(w, a)?.unit.mUnitClass?)?;
            Some(i64::from(co.fields.mTileSize == cu.fields.mTileSize))
        })
        .unwrap_or(0),
        EE_UNITS_CU_SAME_PLAYER => i64::from(o.player() == u.player()),
        EE_UNITS_CU_COPY_CONTACT_HEADING => {
            if let Some(val) = with_unit(a, |x| x.complex.mInitialContactHeading) {
                with_unit_mut(unit, |x| x.complex.mInitialContactHeading = val);
            }
            0
        }
        EE_UNITS_CU_COPY_BEHAVIOR => {
            if let Some(val) = with_unit(a, |x| x.complex.mBehavior) {
                with_unit_mut(unit, |x| x.complex.mBehavior = val);
            }
            0
        }
        EE_UNITS_CU_COPY_HEIGHT => {
            if let Some(val) = with_unit(a, |x| x.complex.mHeight) {
                with_unit_mut(unit, |x| x.complex.mHeight = val);
            }
            0
        }
        EE_UNITS_CU_COPY_HOME_BASE => {
            if let Some(val) = with_unit(a, |x| x.complex.mHomeBase) {
                with_unit_mut(unit, |x| x.complex.mHomeBase = val);
            }
            0
        }
        EE_UNITS_CU_COPY_CONTAINER => {
            if let Some(val) = with_unit(a, |x| x.complex.mContainer) {
                with_unit_mut(unit, |x| x.complex.mContainer = val);
            }
            0
        }
        EE_UNITS_CU_COPY_COMMAND => {
            if let Some(val) = with_unit(a, |x| x.complex.mCommand) {
                with_unit_mut(unit, |x| x.complex.mCommand = val);
            }
            0
        }
        // units round 22 (were the C++ host's): the orbitals' and wheels' angles
        EE_UNITS_CU_WHEEL_ANGLE_ZERO => {
            with_unit_mut(unit, |x| x.complex.mWheels[b as usize].angle = 0.0);
            0
        }
        EE_UNITS_CU_COPY_ORBITAL_ANGLE => {
            if let Some(angle) = with_unit(a, |x| x.complex.mOrbitals[b as usize].angle) {
                with_unit_mut(unit, |x| x.complex.mOrbitals[b as usize].angle = angle);
            }
            0
        }
        EE_UNITS_CU_COPY_WHEEL_ANGLE => {
            if let Some(angle) = with_unit(a, |x| x.complex.mWheels[b as usize].angle) {
                with_unit_mut(unit, |x| x.complex.mWheels[b as usize].angle = angle);
            }
            0
        }
        EE_UNITS_CU_SCRATCH_ORBITAL_KEEP_ANGLE => {
            let angle = with_unit(unit, |x| x.complex.mOrbitals[b as usize].angle).unwrap_or(0.0);
            SCRATCH_ORBITALS.with_borrow_mut(|v| v[b as usize].angle = angle);
            0
        }
        EE_UNITS_CU_SCRATCH_WHEEL_KEEP_ANGLE => {
            let angle = with_unit(unit, |x| x.complex.mWheels[b as usize].angle).unwrap_or(0.0);
            SCRATCH_WHEELS.with_borrow_mut(|v| v[b as usize].angle = angle);
            0
        }
        EE_UNITS_CU_COPY_TURRET_ANGLE => {
            if let Some(angle) = with_unit(a, |x| x.complex.mTurretAngles[b as usize]) {
                with_unit_mut(unit, |x| x.complex.mTurretAngles[b as usize] = angle);
            }
            0
        }
        // the players'
        EE_UNITS_CU_ENEMY_STATE => ulong(P(a).enemy_of(P(u.player()))),
        EE_UNITS_CU_HOSTILE => {
            let (mine, theirs) = (P(u.player()), P(o.player()));
            i64::from(theirs.0 != mine.0 && mine.enemy_of(theirs) != 0)
        }
        EE_UNITS_CU_PLAYER_IS_FRIEND => {
            let (mine, them) = (P(u.player()), P(a));
            i64::from(them.0 == mine.0 || mine.enemy_of(them) == 0)
        }
        EE_UNITS_CU_REFUND_TOTAL => {
            rec::with_player_ref(a, |p| p.saved.mInsuranceRefunds.get(b as usize).copied()).flatten().map(long)?
        }
        EE_UNITS_CU_SET_REFUND_TOTAL => {
            rec::with_player_mut(a, |p| p.saved.mInsuranceRefunds.get_mut(b as usize).map(|slot| *slot = c as i32))
                .flatten()?;
            0
        }
        EE_UNITS_CU_RESOURCE => {
            rec::with_player_ref(a, |p| p.saved.mResourceCaps.get(b as usize).copied()).flatten().map(long)?
        }
        EE_UNITS_CU_VITAL_BUILDINGS => crate::world::game_hooks::with_world(|w| {
            let pid = rec::unit_in(w, unit)?.rts.mPlayer?;
            Some(long(w.player(pid)?.saved.mNumVitalBuildings))
        })
        .unwrap_or(0),
        EE_UNITS_CU_NUM_CAPITOLS => crate::world::game_hooks::with_world(|w| {
            let pid = rec::unit_in(w, unit)?.rts.mPlayer?;
            Some(long(w.player(pid)?.saved.mNumCapitols))
        })
        .unwrap_or(0),
        EE_UNITS_CU_HAS_COMPUTER_PLAYER => i64::from(P(u.player()).has_computer()),
        EE_UNITS_CU_PLAYER_ID | EE_UNITS_CU_DUMP_PLAYER_ID | EE_UNITS_CUM_PLAYER_ID => {
            crate::world::game_hooks::with_world(|w| {
                let pid = rec::unit_in(w, unit)?.rts.mPlayer?;
                Some(ulong(w.player(pid)?.rts.mPlayerID))
            })
            .unwrap_or(0)
        }
        EE_UNITS_CU_HEROES_IN_PRODUCTION => long(P(u.player()).with_fields(|f| f.mNumHeroesInProduction)),
        EE_UNITS_CU_SET_HEROES_IN_PRODUCTION => {
            P(u.player()).with_fields_mut(|f| f.mNumHeroesInProduction = b as i32);
            0
        }
        EE_UNITS_CU_HERO_LIMIT => long(P(u.player()).with_fields(|f| f.mHeroLimit)),
        EE_UNITS_CU_JIT_MANUFACTURING => i64::from(P(u.player()).with_fields(|f| f.mJITManufacturing)),
        EE_UNITS_CU_INSTANT_BUILD => i64::from(P(u.player()).with_fields(|f| f.mInstantBuild)),
        // UnitClassUpgrade (mStats) reads via World::upgrades.
        EE_UNITS_CU_STATS_RANGE => bits(rec::with_unit_stats(unit, |s| s.mRange).unwrap_or(0.0)),
        EE_UNITS_CU_STATS_SCALE => bits(rec::with_unit_stats(unit, |s| s.mScale).unwrap_or(0.0)),
        EE_UNITS_CUM_STATS_SCALE => {
            f[0] = rec::with_unit_stats(unit, |s| s.mScale).unwrap_or(0.0);
            0
        }
        EE_UNITS_CU_FIRES_OVER_WALLS => i64::from(rec::with_unit_stats(unit, |s| s.mCanFireOverWalls).unwrap_or(false)),
        EE_UNITS_CU_STATS_AREA_TEMPLATE => {
            long(rec::with_unit_stats(unit, |s| s.mAreaEffectTemplates.get(b as usize).copied()).flatten()?)
        }
        EE_UNITS_CU_STATS_RELOAD_TIME => long(rec::with_unit_stats(unit, |s| s.mReloadTime).unwrap_or(0)),
        EE_UNITS_CU_STATS_POWER_REGENERATION => long(rec::with_unit_stats(unit, |s| s.mPowerRegeneration).unwrap_or(0)),
        EE_UNITS_CU_STATS_ATTACK => bits(rec::with_unit_stats(unit, |s| s.mAttack).unwrap_or(0.0)),
        EE_UNITS_CU_STATS_MAX_VELOCITY => bits(rec::with_unit_stats(unit, |s| s.mMaxVelocity).unwrap_or(0.0)),
        EE_UNITS_CUM_MAX_HIT_POINTS => long(rec::with_unit_stats(unit, |s| s.mMaxHitPoints).unwrap_or(0)),
        EE_UNITS_CU_AREA_EFFECT_OF => bits(rec::with_unit_stats(a, |s| s.mAreaEffect).unwrap_or(0.0)),
        // the class upgrade `a`'s
        EE_UNITS_CU_UPGRADE_MAX_HIT_POINTS => {
            long(crate::world::unit_class_upgrade::with_upgrade(a, |upg| upg.fields.mMaxHitPoints).unwrap_or(0))
        }
        EE_UNITS_CU_UPGRADE_POWER => {
            long(crate::world::unit_class_upgrade::with_upgrade(a, |upg| upg.fields.mPower).unwrap_or(0))
        }
        EE_UNITS_CU_UPGRADE_FLIGHT_TIME => {
            long(crate::world::unit_class_upgrade::with_upgrade(a, |upg| upg.fields.mFlightTime).unwrap_or(0))
        }
        EE_UNITS_CU_UPGRADE_RELOAD_TIME => {
            long(crate::world::unit_class_upgrade::with_upgrade(a, |upg| upg.fields.mReloadTime).unwrap_or(0))
        }
        EE_UNITS_CU_MODEL_START_FRAME => {
            rec::with_graphic_fields(a, |g| long(g.mStartFrames[b as usize] as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_MODEL_LAST_FRAME => {
            rec::with_graphic_fields(a, |g| long(g.mLastFrames[b as usize] as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_MODEL_SOUND1_FRAME => {
            rec::with_graphic_fields(a, |g| long(g.mSound1Frames[b as usize] as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_MODEL_SOUND2_FRAME => {
            rec::with_graphic_fields(a, |g| long(g.mSound2Frames[b as usize] as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_GRAPHIC_START_FRAME => {
            rec::with_graphic_fields(a, |g| ulong(g.mStartFrames[b as usize])).unwrap_or(0)
        }
        EE_UNITS_CU_GRAPHIC_FRAME_COUNT => {
            rec::with_graphic_fields(a, |g| ulong(g.mFrameCounts[b as usize])).unwrap_or(0)
        }
        EE_UNITS_CU_GRAPHIC_LAST_FRAME => {
            rec::with_graphic_fields(a, |g| ulong(g.mLastFrames[b as usize])).unwrap_or(0)
        }
        EE_UNITS_CU_ATC_CARGO => {
            let kind = with_the_class(|cls| long(cls.fields.mAirTrafficType));
            crate::units::uc_view::player_atc(u.player(), kind)
                .and_then(|c| atc::with_atc(c, |a| a.cargo(b as i32) as i64))
                .unwrap_or(0)
        }
        // Remaining raw-pointer ops: EePhysicsSwapList (from player_body) and GeTransformation copy (from cu_create_init).
        // SAFETY: the host's contract: each statement reads or writes a member of live objects, as its C++ did.
        _ => unsafe {
            match op {
                // units round 14: the bodies' own copies of a transformation (Init's placement)
                EE_UNITS_CU_TRANSFORMATION_COPY => {
                    *pm::<[[f32; 4]; 4]>(b as u64) = *pc::<[[f32; 4]; 4]>(a);
                    0
                }
                // the physics' swaps (ee_game physics.rs EePhysicsSwapList, game core round 27: the (old, new) pairs'
                // data and their count; was a std::vector<EEPUnitSwap>)
                EE_UNITS_CU_PAIRS_SIZE => *pc::<usize>(a).add(1) as i64,
                EE_UNITS_CU_PAIR_UNIT => *(*pc::<*const u64>(a)).add(2 * b as usize + (c != 0) as usize) as i64,
                _ => return None,
            }
        },
    };
    Some(v)
}

/// `kActionIdle`, `kHiddenFlagMoved`, `kMovementAir`, `kResourceNone`
const CU_VIEW_ACTION_IDLE: u32 = 5000;
const CU_VIEW_HIDDEN_FLAG_MOVED: u8 = 16;
const CU_VIEW_MOVEMENT_AIR: u8 = 1;
const CU_VIEW_RESOURCE_NONE: u32 = 0;

/// `gWorld.mPlayers[index]`
fn world_player(index: u64) -> u64 {
    crate::world::game_hooks::with_world(|w| {
        crate::ids::PlayerId::from_index(index as usize)
            .and_then(|id| w.player(id))
            .map_or(0, |p| std::ptr::from_ref(p) as usize as u64)
    })
}

/// The answer of `ee_units_eu_host`'s statement `op` (EEUnit.cpp; the statements of eu_hit.rs and eu_body.rs) when
/// it is a plain record read or store (None: the game's host answers it).
pub(crate) fn eu_view(op: i32, unit: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::units::eu_body::*;
    use crate::units::eu_hit::*;
    let u = U(unit);
    let o_handle = if a != 0 { a } else { unit };
    let o = U(o_handle);
    let v = match op {
        // units round 22 (was the C++ host's): gWorld.mMap->GetTile(b, c)->IsVisibleTo(unit's player)
        EE_UNITS_EU_TILE_VISIBLE => {
            let player = u.player();
            i64::from(tile_seen(map_tile(b, c) as u64, player, 0))
        }
        // EECPUnitsOnDealt(gWorld.mPlayers[b]->mComputerPlayer, c, unit): the per-unit interface's hit event
        // (player/tech round 8; was EECPNextUnits.cpp's)
        EE_UNITS_EU_ON_DEALT => {
            let cp = crate::units::rec::with_player_ref(world_player(b as u64), |p| p.objects.mComputerPlayer.raw())
                .unwrap_or(0) as u64;
            if cp != 0 && unit != 0 {
                crate::ai::units_bind::ee_ai_units_on_dealt(cp, c as i32, unit);
            }
            0
        }
        // units round 16 (fork C): the air traffic's tile distance (`theOther`: `a`, else the unit)
        EE_UNITS_EU_TILE_DISTANCE_SQUARED => i64::from(atc::unit_tile_distance_squared(p(unit), p(o_handle)).to_bits()),
        // units round 15 (fork D): the class's badly-hurt body
        EE_UNITS_EU_BADLY_HURT => {
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_BADLY_HURT,
                (rec::unit_class_handle(unit), 0),
                (unit, 0, 0),
                None,
            );
            0
        }
        EE_UNITS_EU_COMPLEX => u.complex().0 as i64,
        EE_UNITS_EU_IN_CINEMATIC => crate::units::goal_obj::with_world_read(|t| {
            crate::world::WorldView::global(t).map_or(0, |w| i64::from(w.fields().get().mInCinematic))
        }),
        EE_UNITS_EU_REGIONS => {
            crate::world::game_hooks::with_world(|w| w.map().map_or(0, |m| m.unit_regions_handle() as i64))
        }
        EE_UNITS_EU_SET_TILE => {
            let pos = (map_tile(b, c) != 0).then(|| crate::ids::TilePos::new(b as u16, c as u16));
            u.set_tile(pos);
            0
        }
        EE_UNITS_EU_MAP_TILE_EXISTS => i64::from(map_tile(b, c) != 0),
        EE_UNITS_EU_TERRAIN_OF => rec::with_tile_mut(o.tile(), |t| i64::from(t.terrain_type())).unwrap_or(0),
        // units round 14: EEComplexUnit::ApplyMorale (the formula's CBMO record as the C++ made it)
        EE_UNITS_EU_APPLY_MORALE => {
            let (positive, negative) = rec::with_units(|units| {
                let cx = units.get_by_handle(unit).and_then(|x| x.unit.mComplexUnit).and_then(|id| units.get(id));
                cx.map_or((0, 0), |x| (x.complex.mPositiveMorale, x.complex.mNegativeMorale))
            });
            let rules = &crate::tech::civ::rules().combat;
            let input = crate::combat::EeCombatMoraleIn {
                value: b as i32,
                positive,
                negative,
                positive_share: rules.positive_morale,
                negative_share: rules.negative_morale,
            };
            i64::from(crate::combat::captured::ee_combat_morale_captured(&input))
        }
        EE_UNITS_EU_HIT_BADLY_HURT => i64::from(CU_VIEW_HIT_OUT.with(|h| h.get()).badly_hurt),
        EE_UNITS_EU_HIT_NEW_POINTS => i64::from(CU_VIEW_HIT_OUT.with(|h| h.get()).hit_points),
        EE_UNITS_EU_DISABLED_UNPROTECTED => i64::from(disabled_unprotected(u.complex())),
        EE_UNITS_EU_START_UNDER_ATTACK => {
            body(EE_UNITS_CU_DO_START_ACTION, u.complex().0, CU_VIEW_ACTION_UNDER_ATTACK, 0, 0)
        }
        EE_UNITS_EU_SET_LAST_ATTACKER => {
            crate::units::eu_more::game::ee_units_eu_more(
                crate::units::eu_more::EE_UNITS_EUM_DO_SET_LAST_ATTACKER,
                u.complex().0 as usize as _,
                a as usize as _,
                0,
                0,
            );
            0
        }
        EE_UNITS_EU_TARGETABLE => {
            i64::from(crate::units::uu_ffi::ee_units_uu_targetable(unit, rec::unit_class_handle(o_handle), 0))
        }
        EE_UNITS_EU_CLOAKED_ENEMY => {
            i64::from(crate::units::uu_ffi::ee_units_uu_cloaked_enemy(unit, current_player()?))
        }
        EE_UNITS_EU_PREVIOUS_PART => rec::with_units(|units| {
            let prev = units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .and_then(|x| x.complex.mPreviousPart);
            units.handle_of_opt(prev)
        }) as i64,
        EE_UNITS_EU_NO_PREVIOUS_PART => i64::from(rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .is_none_or(|x| x.complex.mPreviousPart.is_none())
        })),
        EE_UNITS_EU_HIT_POINTS => with_unit(unit, |x| long(x.unit.mHitPoints)).unwrap_or(0),
        EE_UNITS_EU_SET_HIT_POINTS => {
            with_unit_mut(unit, |x| x.unit.mHitPoints = b as i32);
            0
        }
        EE_UNITS_EU_HAS_SPARKS => {
            rec::with_unit_class(unit, |_, cls| i64::from(!cls.links.mImpactSparksEffect.is_null())).unwrap_or(0)
        }
        EE_UNITS_EU_HAS_BLOOD => {
            rec::with_unit_class(unit, |_, cls| i64::from(!cls.links.mImpactBloodEffect.is_null())).unwrap_or(0)
        }
        EE_UNITS_EU_HAS_DEATH_EFFECT => {
            rec::with_unit_class(unit, |_, cls| i64::from(!cls.links.mDeathEffect.is_null())).unwrap_or(0)
        }
        EE_UNITS_EU_DAMAGE_EFFECT => {
            rec::with_unit_class(unit, |_, cls| cls.links.mDamageEffect.raw() as i64).unwrap_or(0)
        }
        EE_UNITS_EU_ON_MAP => i64::from(o.tile_node() != 0),
        EE_UNITS_EU_HAS_TILE_NODE => i64::from(u.tile_node() != 0),
        EE_UNITS_EU_SHOWS_DAMAGE => i64::from(rec::with_units(|units| {
            let Some(x) = units.get_by_handle(unit) else { return true };
            if x.rts.mTileNode.is_none() {
                return true;
            }
            x.unit.mComplexUnit.and_then(|id| units.get(id)).is_some_and(|cx| cx.complex.mIsBuilt)
        })),
        EE_UNITS_EU_IS_ENEMY => {
            let (mine, theirs) = (P(u.player()), P(o.player()));
            i64::from(theirs.0 != mine.0 && mine.enemy_of(theirs) != 0)
        }
        EE_UNITS_EU_ENEMY_OF => i64::from(P(u.player()).enemy_of(P(o.player())) != 0),
        EE_UNITS_EU_SAME_PLAYER => i64::from(o.player() == u.player()),
        EE_UNITS_EU_OWNER => rec::with_units(|units| {
            let owner = units
                .get_by_handle(o_handle)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .and_then(|x| x.complex.mOwner);
            units.handle_of_opt(owner)
        }) as i64,
        EE_UNITS_EU_COMPLEX_OF => o.complex().0 as i64,
        EE_UNITS_EU_IS_IDLE => {
            let action = rec::with_units(|units| {
                units
                    .get_by_handle(unit)
                    .and_then(|x| x.unit.mComplexUnit)
                    .and_then(|id| units.get(id))
                    .map_or(0, |x| crate::ids::ActionHandle::opt_u64(x.complex.mCommand))
            });
            i64::from(crate::units::script::action_kind(action) == Some(CU_VIEW_ACTION_IDLE))
        }
        EE_UNITS_EU_NUM_PLAYERS => crate::units::goal_obj::with_world_read(|t| {
            crate::world::WorldView::global(t).map_or(0, |w| ulong(w.rts().get().mNumPlayers))
        }),
        EE_UNITS_EU_FIRST_PLAYER_ID => crate::world::game_hooks::with_world(|w| {
            crate::ids::PlayerId::new(0).and_then(|id| w.player(id)).map_or(0, |p| ulong(p.rts.mPlayerID))
        }),
        EE_UNITS_EU_IS_CURRENT_PLAYER => i64::from(u.player() == current_player()?),
        EE_UNITS_EU_HAS_MAP => crate::units::goal_obj::with_world_read(|t| {
            crate::world::WorldView::global(t).map_or(0, |w| i64::from(!w.rts().get().mMap.is_null()))
        }),
        EE_UNITS_EU_TILE_X => with_unit(o_handle, |x| long(x.rts.mTileX)).unwrap_or(0),
        EE_UNITS_EU_TILE_Y => with_unit(o_handle, |x| long(x.rts.mTileY)).unwrap_or(0),
        EE_UNITS_EU_SET_TILE_X => {
            with_unit_mut(unit, |x| x.rts.mTileX = b as i32);
            0
        }
        EE_UNITS_EU_SET_TILE_Y => {
            with_unit_mut(unit, |x| x.rts.mTileY = b as i32);
            0
        }
        EE_UNITS_EU_TILE => u.tile() as i64,
        EE_UNITS_EU_CONTAINER => rec::with_units(|units| {
            let cont = units.get_by_handle(a).and_then(|x| x.complex.mContainer);
            units.handle_of_opt(cont)
        }) as i64,
        EE_UNITS_EU_CATEGORY => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_EU_UNIT_TYPE => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mUnitType)).unwrap_or(0),
        EE_UNITS_EU_CLASS_TILE_SIZE => rec::with_unit_class(unit, |_, cls| long(cls.fields.mTileSize)).unwrap_or(0),
        EE_UNITS_EU_CLASS_INACTIVE => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mIsInactive)).unwrap_or(0)
        }
        EE_UNITS_EU_HAS_INFLUENCE => {
            rec::with_unit_class(unit, |_, cls| i64::from(cls.fields.mInfluence != 0)).unwrap_or(0)
        }
        EE_UNITS_EU_CLASS_HIDES => rec::with_unit_class(unit, |_, cls| {
            let k = &cls.fields;
            i64::from(
                k.mIsObstacle && k.mDomains & CU_VIEW_MOVEMENT_AIR == 0 && !k.mIsProjectile && k.mMaxVelocity == 0.0,
            )
        })
        .unwrap_or(0),
        EE_UNITS_EU_COMPLEX_CATEGORY => crate::world::game_hooks::with_world(|w| {
            let cx = rec::unit_in(w, unit)?.unit.mComplexUnit.and_then(|id| w.units().get(id))?;
            Some(ulong(w.class(cx.unit.mUnitClass?)?.fields.mCategory))
        })
        .unwrap_or(0),
        EE_UNITS_EU_TARGET_SEARCH_TIMER => rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .map_or(0, |x| long(x.complex.mTargetSearchTimer))
        }),
        EE_UNITS_EU_CLEAR_TARGET_SEARCH_TIMER => {
            rec::with_units_mut(|units| {
                if let Some(id) = units.get_by_handle(unit).and_then(|x| x.unit.mComplexUnit) {
                    if let Some(x) = units.get_mut(id) {
                        x.complex.mTargetSearchTimer = 0;
                    }
                }
            });
            0
        }
        EE_UNITS_EU_AMMUNITION => rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .map_or(0, |x| ulong(x.complex.mAmmunition))
        }),
        EE_UNITS_EU_FLIGHT_TIME => rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .map_or(0, |x| long(x.complex.mFlightTime))
        }),
        EE_UNITS_EU_CLEAR_FLIGHT_TIME => {
            rec::with_units_mut(|units| {
                if let Some(id) = units.get_by_handle(unit).and_then(|x| x.unit.mComplexUnit) {
                    if let Some(x) = units.get_mut(id) {
                        x.complex.mFlightTime = 0;
                    }
                }
            });
            0
        }
        EE_UNITS_EU_KEEP_COLLISION_COUNT => {
            rec::with_units_mut(|units| {
                if let Some(id) = units.get_by_handle(unit).and_then(|x| x.unit.mComplexUnit) {
                    if let Some(x) = units.get_mut(id) {
                        x.complex.mF24C = x.complex.mCollisionResolutionCount;
                    }
                }
            });
            0
        }
        EE_UNITS_EU_CLEAR_COLLISION_COUNT => {
            rec::with_units_mut(|units| {
                if let Some(id) = units.get_by_handle(unit).and_then(|x| x.unit.mComplexUnit) {
                    if let Some(x) = units.get_mut(id) {
                        x.complex.mCollisionResolutionCount = 0.0;
                    }
                }
            });
            0
        }
        EE_UNITS_EU_PLAYER_ID => crate::world::game_hooks::with_world(|w| {
            let pid = rec::unit_in(w, unit)?.rts.mPlayer?;
            Some(ulong(w.player(pid)?.rts.mPlayerID))
        })
        .unwrap_or(0),
        EE_UNITS_EU_MARK_MOVED => {
            with_unit_mut(unit, |x| {
                x.hidden_flags.fetch_or(CU_VIEW_HIDDEN_FLAG_MOVED, std::sync::atomic::Ordering::Relaxed);
            });
            0
        }
        EE_UNITS_EU_SET_RESOURCE_AMOUNT => {
            with_unit_mut(unit, |x| x.unit.mResourceAmount = b as i32);
            0
        }
        EE_UNITS_EU_TAKE_RESOURCE => {
            with_unit_mut(unit, |x| x.unit.mResourceAmount = x.unit.mResourceAmount.wrapping_sub(b as i32));
            0
        }
        EE_UNITS_EU_RESOURCE_AMOUNT => with_unit(unit, |x| long(x.unit.mResourceAmount)).unwrap_or(0),
        EE_UNITS_EU_RESOURCE_AMOUNT_OF => with_unit(o_handle, |x| long(x.unit.mResourceAmount)).unwrap_or(0),
        EE_UNITS_EU_RESOURCE_TYPE_OF => with_unit(o_handle, |x| ulong(x.unit.mResourceType)).unwrap_or(0),
        EE_UNITS_EU_CATEGORY_OF => rec::with_unit_class(o_handle, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_EU_UNIT_TYPE_OF => {
            rec::with_unit_class(o_handle, |_, cls| long(cls.fields.mUnitType as i32)).unwrap_or(0)
        }
        EE_UNITS_EU_TILE_SIZE_OF => rec::with_unit_class(o_handle, |_, cls| long(cls.fields.mTileSize)).unwrap_or(0),
        EE_UNITS_EU_IS_BUILT_OF => i64::from(rec::with_units(|units| {
            units
                .get_by_handle(o_handle)
                .and_then(|x| x.unit.mComplexUnit)
                .and_then(|id| units.get(id))
                .is_some_and(|x| x.complex.mIsBuilt)
        })),
        EE_UNITS_EU_HIT_POINTS_OF => with_unit(o_handle, |x| long(x.unit.mHitPoints)).unwrap_or(0),
        EE_UNITS_EU_HIT_FORMULA => {
            let input = crate::combat::EeCombatHitPointsIn {
                hit_points: b as i32,
                damage: c as i32,
                max_hit_points: rec::with_unit_stats(unit, |s| s.mMaxHitPoints).unwrap_or(0),
            };
            let out = crate::combat::captured::ee_combat_hit_points_captured(&input);
            CU_VIEW_HIT_OUT.with(|h| h.set(out));
            0
        }
        EE_UNITS_EU_REGIONS_SIZE => rec::with_read(|t| {
            let map = crate::world::WorldView::global(t)?.map()?;
            (map.unit_regions() as usize == a as usize)
                .then(|| map.unit_regions_ref().map(|r| i64::from(r.size())))
                .flatten()
        })
        .unwrap_or(0),
        EE_UNITS_EU_HAS_DEATH_SOUND => {
            i64::from(rec::with_unit_upgrade(unit, |upg| !upg.links.mDeathSound.is_null()).unwrap_or(false))
        }
        EE_UNITS_EU_CARRIES => i64::from(rec::with_unit_stats(unit, |s| s.mCarryAmount > 0).unwrap_or(false)),
        EE_UNITS_EU_FULL_HEALTH_OF => {
            let hp = with_unit(o_handle, |x| x.unit.mHitPoints).unwrap_or(0);
            i64::from(rec::with_unit_stats(o_handle, |s| hp == s.mMaxHitPoints).unwrap_or(false))
        }
        _ => return None,
    };
    Some(v)
}

/// The answer of the unit host's eu_more.rs statement `op` (EEUnit.cpp; eu_more.rs's and eu_describe.rs's statements)
/// when it is a plain record read or store (None: the game's host answers it).
///
pub(crate) fn eum_view(op: i32, unit: u64, a: u64, b: i64) -> Option<i64> {
    use crate::units::eu_describe::*;
    use crate::units::eu_more::*;
    let u = U(unit);
    let o = U(a);
    let v = match op {
        EE_UNITS_EUM_GAME_TIME => game_time(),
        EE_UNITS_EUM_AS_UNIT => {
            if a != 0 && o.object_kind() >= crate::units::kinds::EE_OBJECT_UNIT {
                a as i64
            } else {
                0
            }
        }
        EE_UNITS_EUM_ZERO_HIT_POINTS => {
            with_unit_mut(unit, |u| u.unit.mHitPoints = 0);
            0
        }
        EE_UNITS_EUM_SET_HIT_POINTS_FIELD => {
            with_unit_mut(unit, |u| u.unit.mHitPoints = b as i32);
            0
        }
        EE_UNITS_EUM_HIT_POINTS_OF => with_unit(a, |u| long(u.unit.mHitPoints)).unwrap_or(0),
        EE_UNITS_EUM_HAS_COMPLEX => i64::from(with_unit(unit, |u| u.unit.mComplexUnit.is_some()).unwrap_or(false)),
        EE_UNITS_EUM_COPY_RESOURCE_TYPE => {
            let rt = with_unit(a, |u| u.unit.mResourceType).unwrap_or(0);
            with_unit_mut(unit, |u| u.unit.mResourceType = rt);
            0
        }
        EE_UNITS_EUM_COPY_RESOURCE_AMOUNT => {
            let ra = with_unit(a, |u| u.unit.mResourceAmount).unwrap_or(0);
            with_unit_mut(unit, |u| u.unit.mResourceAmount = ra);
            0
        }
        EE_UNITS_EUM_ZERO_RESOURCE_AMOUNT => {
            with_unit_mut(unit, |u| u.unit.mResourceAmount = 0);
            0
        }
        EE_UNITS_EUM_RESOURCE_TYPE_NONE => {
            with_unit_mut(unit, |u| u.unit.mResourceType = CU_VIEW_RESOURCE_NONE);
            0
        }
        EE_UNITS_EUM_HAS_RESOURCE => {
            i64::from(with_unit(unit, |u| u.unit.mResourceType != CU_VIEW_RESOURCE_NONE).unwrap_or(false))
        }
        EE_UNITS_EUM_SET_PLAYER => {
            u.set_player(a);
            0
        }
        EE_UNITS_EUM_SET_CLASS => {
            let cid = crate::world::unit_class::class_id_of_handle(a);
            with_unit_mut(unit, |u| u.unit.mUnitClass = cid);
            0
        }
        EE_UNITS_EUM_SET_COMPLEX_SELF => {
            rec::with_units_mut(|units| {
                if let Some(id) = units.id_of_handle(unit) {
                    if let Some(u) = units.get_mut(id) {
                        u.unit.mComplexUnit = Some(id);
                    }
                }
            });
            0
        }
        EE_UNITS_EUM_CLEAR_CLASS => {
            with_unit_mut(unit, |u| u.unit.mUnitClass = None);
            0
        }
        EE_UNITS_EUM_CLEAR_COMPLEX => {
            with_unit_mut(unit, |u| u.unit.mComplexUnit = None);
            0
        }
        EE_UNITS_EUM_CLEAR_HIDDEN => {
            with_unit_mut(unit, |u| u.hidden_flags.store(0, std::sync::atomic::Ordering::Relaxed));
            0
        }
        EE_UNITS_EUM_CLEAR_STATS => {
            with_unit_mut(unit, |u| u.unit.mStats = None);
            0
        }
        EE_UNITS_EUM_CATEGORY_OF => {
            crate::units::host_fwd::with_unit_and_class(a, |_, _, cls| cls.map(|c| ulong(c.fields.mCategory)))
                .flatten()
                .unwrap_or(0)
        }
        EE_UNITS_EUM_LAST_ATTACKER => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |u| units.handle_of_opt(u.complex.mLastAttacker))
        }) as i64,
        EE_UNITS_EUM_SET_LAST_ATTACKER => {
            rec::with_units_mut(|units| {
                let attacker = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(u) = units.get_by_handle_mut(unit) {
                    u.complex.mLastAttacker = attacker;
                }
            });
            0
        }
        EE_UNITS_EUM_CX_ZERO_DISABLED_REASON => {
            with_unit_mut(unit, |u| u.complex.mDisabledReason = 0);
            0
        }
        EE_UNITS_EUM_SET_OBJECT_KIND => {
            u.set_object_kind(b as u8);
            0
        }
        EE_UNITS_EUM_SET_INVALID => {
            with_unit_mut(unit, |u| u.rts.mIsValid = false);
            0
        }
        _ => return None,
    };
    Some(v)
}

/// The answer of `ee_units_uh_host`'s statement `op` (EEUnitHost.cpp; uh_body.rs's statements: units by id, other
/// objects by address) when it is a plain record read or store (None: the game's host answers it).
pub(crate) fn uh_view(op: i32, a: u64, b: u64, _c: i64, _d: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::goal_spec::resolve;
    use crate::units::uh_body::*;
    // `ComplexOf(a)` / `UnitOf(a)` (the registry's unit of the id a), the object b
    let id_h = || resolve(a as u32);
    let o = U(b);
    let v = match op {
        EE_UNITS_UH_MAP_TILE => map_tile(_c, _d),
        EE_UNITS_UH_TILE_UNITS => {
            rec::with_tile_mut(b, |t| crate::world::map::tile_cursor::first(t) as i64).unwrap_or(0)
        }
        EE_UNITS_UH_NODE_NEXT => crate::world::map::tile_cursor::next(b) as i64,
        EE_UNITS_UH_TILE_HEIGHT => {
            f[0] = rec::with_tile_mut(b, |t| t.height()).unwrap_or(0.0);
            0
        }
        EE_UNITS_UH_TILE_X => rec::with_unit(id_h(), |u| long(u.rts.mTileX)).unwrap_or(0),
        EE_UNITS_UH_TILE_Y => rec::with_unit(id_h(), |u| long(u.rts.mTileY)).unwrap_or(0),
        EE_UNITS_UH_OBJECT_ID => rec::with_unit(b, |u| i64::from(low32(u.rts.mUnitID))).unwrap_or(0),
        EE_UNITS_UH_SET_SHIFT_QUEUED => {
            rec::with_unit_mut(rec::complex_handle(id_h()), |u| u.complex.mHasShiftQueuedBuild = true);
            0
        }
        EE_UNITS_UH_PLAYER_ID => rec::with_player(a, |p| ulong(p.rts().get().mPlayerID)).unwrap_or(0),
        EE_UNITS_UH_UNIT_TYPE_OF => rec::with_unit_class(b, |_, c| ulong(c.fields.mUnitType)).unwrap_or(0),
        EE_UNITS_UH_COMPLEX_OF_UNIT => rec::complex_handle(b) as i64,
        EE_UNITS_UH_COMPLEX | EE_UNITS_UH_UNIT_OF => id_h() as i64,
        EE_UNITS_UH_UNIT_TILE => rec::unit_tile_handle(id_h()) as i64,
        EE_UNITS_UH_MAX_VELOCITY => {
            f[0] = rec::with_read(|t| Some(rec::unit_view(t, id_h())?.stats()?.fields().get().mMaxVelocity))
                .unwrap_or(0.0);
            0
        }
        EE_UNITS_UH_GOAL_STATE => {
            rec::with_unit(id_h(), |u| u.complex.mGoalState.map_or(0, GoalId::to_raw) as i64).unwrap_or(0)
        }
        EE_UNITS_UH_GOAL_KIND => i64::from(crate::units::goal_obj::goal_kind_at(b as usize)),
        EE_UNITS_UH_HAS_TILE_NODE => i64::from(o.tile_node() != 0),
        EE_UNITS_UH_STATS_CREATION_SOUND => {
            rec::with_read(|t| Some(rec::unit_view(t, b)?.stats()?.links().mCreationSound.raw() as i64)).unwrap_or(0)
        }
        EE_UNITS_UH_CAN_GARRISON => rec::with_unit_class(id_h(), |_, c| i64::from(c.fields.mCanGarrison)).unwrap_or(0),
        // units round 22 (was the C++ host's, with its sUhPower): the Bundeswehr power's technology is node b's
        // first prerequisite
        EE_UNITS_UH_NODE_BUNDESWEHR => {
            let bundeswehr = crate::tech_consts::EECivPowerID::kCivPowerBundeswehr as i32;
            let t = crate::world::WorldRead::begin();
            let first =
                crate::world::tech_view::NodeView::of(&t, b).and_then(|n| n.data()).map(|d| d.mPrerequisite1 as i64);
            i64::from(crate::tech::civ::with_tables(|t| {
                t.power(bundeswehr).is_some_and(|p| first == Some(i64::from(p.mTechnology)))
            }))
        }
        EE_UNITS_UH_CURRENT_PLAYER_ID => rec::with_read(|t| {
            crate::world::WorldView::global(t)?.current_player().map(|p| ulong(p.rts().get().mPlayerID))
        })?,
        _ => return None,
    };
    Some(v)
}

/// `gWorld.GetCurrentPlayer()` (None for an index outside the 17 slots, which the C++ read past)
fn current_player() -> Option<u64> {
    crate::units::goal_obj::with_world_read(|t| {
        crate::world::WorldView::global(t).and_then(|w| w.current_player()).map(|p| p.handle())
    })
}

/// The answer of the AI step's statement `op` (ai.rs's statements; the calls: EEUnitAI.cpp) when it is a plain
/// record read or store (None: the game's host answers it).
pub(crate) fn ai_view(op: i32, unit: u64, a: u64, b: i64) -> Option<i64> {
    use crate::units::ai::*;
    let u = U(unit);
    let v = match op {
        // units round 15 (fork D): the statements that were one Rust call
        EE_UNITS_AI_H_DROP_FINISHED_GOALS => {
            goals::ee_units_unit_drop_finished_goals(unit, false);
            0
        }
        EE_UNITS_AI_H_UPDATE_CAMOUFLAGE => body(EE_UNITS_CU_DO_UPDATE_CAMOUFLAGE, unit, b as i32 as i64, 0, 0),
        EE_UNITS_AI_H_COMMAND_TYPE => u.command_type(),
        EE_UNITS_AI_H_NEXT_TRIGGER_TIME => ulong(with_unit(unit, |x| x.complex.mNextTriggerTime).unwrap_or(0)),
        EE_UNITS_AI_H_GOAL_KIND => u.goal_kind().map_or(-1, i64::from),
        EE_UNITS_AI_H_COMMAND => {
            with_unit(unit, |x| crate::ids::ActionHandle::opt_raw(x.complex.mCommand) as i64).unwrap_or(0)
        }
        EE_UNITS_AI_H_HAS_GOAL => i64::from(with_unit(unit, |x| x.complex.mGoalState.is_some()).unwrap_or(false)),
        EE_UNITS_AI_H_ACTION_TYPE => i64::from(crate::units::script::action_kind(a).unwrap_or(0)),
        EE_UNITS_AI_H_SET_COMMAND => {
            with_unit_mut(unit, |x| x.complex.mCommand = crate::ids::ActionHandle::from_u64(a));
            0
        }
        EE_UNITS_AI_H_SET_NEXT_TRIGGER_TIME => {
            with_unit_mut(unit, |x| x.complex.mNextTriggerTime = b as u32);
            0
        }
        EE_UNITS_AI_H_UNIT_ID => ulong(with_unit(unit, |x| x.rts.mUnitID).unwrap_or(0)),
        EE_UNITS_AI_H_IS_CITIZEN => i64::from(with_unit(unit, |x| x.complex.mIsCitizen).unwrap_or(false)),
        EE_UNITS_AI_H_GAME_TIME => game_time(),
        _ => return None,
    };
    Some(v)
}

/// The answer of the cloaking utilities' statement `op` (uu_cloak.rs's statements) when it is a plain record read or
/// store (None: a world call, the sight host's: EEComplexUnit.cpp). Units round 14: EECloakingUtilities.cpp is gone.
pub(crate) fn ck_view(op: i32, a: u64, c: i64, d: i64) -> Option<i64> {
    use crate::units::uu_cloak::*;
    let o = U(a);
    let v = match op {
        EE_UNITS_CK_COMMAND_TYPE => o.command_type(),
        EE_UNITS_CK_ROT_FRACTION => crate::world::game_hooks::with_world(|w| {
            let u = rec::unit_in(w, a)?;
            let cx_u = u.unit.mComplexUnit.and_then(|id| w.units().get(id))?;
            let cls = w.class(u.unit.mUnitClass?)?;
            Some(bits(cx_u.complex.mRottingAwayTime as f32 / cls.fields.mRottingTime as f32))
        })
        .unwrap_or(0),
        EE_UNITS_CK_HAS_ROTTING_TIME => {
            rec::with_unit_class(a, |_, cls| i64::from(cls.fields.mRottingTime != 0)).unwrap_or(0)
        }
        EE_UNITS_CK_IS_CLOAKABLE => with_unit(a, |u| i64::from(u.complex.mIsCloakable)).unwrap_or(0),
        EE_UNITS_CK_IS_CLOAKED => with_unit(a, |u| i64::from(u.complex.mIsCloaked)).unwrap_or(0),
        EE_UNITS_CK_OPACITY => with_unit(a, |u| bits(u.complex.mOpacity)).unwrap_or(0),
        EE_UNITS_CK_CURRENT_PLAYER => current_player()? as i64,
        EE_UNITS_CK_PLAYER => o.player() as i64,
        EE_UNITS_CK_ENEMY_OF_VIEWER => ulong(P(o.player()).enemy_of(P(current_player()?))),
        EE_UNITS_CK_OBSERVER => {
            let cp = current_player()?;
            rec::with_player_ref(cp, |p| i64::from(p.rts.mObserverMode)).unwrap_or(0)
        }
        EE_UNITS_CK_CLOAKED => with_unit(a, |u| long(u.complex.mCloaked as i32)).unwrap_or(0),
        EE_UNITS_CK_CLEAR_CLOAKED => {
            with_unit_mut(a, |u| u.complex.mCloaked = 0);
            0
        }
        EE_UNITS_CK_KEEP_CLOAK => {
            with_unit_mut(a, |u| u.complex.mCloaked = c as u32);
            0
        }
        EE_UNITS_CK_TERRAIN => match map_tile(c, d) {
            0 => -1,
            tile => rec::with_tile_mut(tile as u64, |t| i64::from(t.terrain_type())).unwrap_or(-1),
        },
        EE_UNITS_CK_IS_EDGE => {
            let t = WorldRead::begin();
            let m = crate::world::MapView::of(&t, world_map())?;
            let r = &m.as_map().rts;
            let (x, y) = (c as i32, d as i32);
            i64::from(
                x.wrapping_add(y) == r.mL195608
                    || y.wrapping_sub(x) == r.mL195610
                    || x.wrapping_add(y) == r.mL19560C
                    || x.wrapping_sub(y) == r.mL195610,
            )
        }
        EE_UNITS_CK_IS_LAND => i64::from(crate::astar::continent_grid::is_land(c as i32)),
        EE_UNITS_CK_FIRST_UNIT => crate::world::game_hooks::world_units_first() as i64,
        EE_UNITS_CK_NEXT_UNIT => rec::tile_node_links(o.tile_node()).0 as i64,
        EE_UNITS_CK_TILE_X => with_unit(a, |u| long(u.rts.mTileX)).unwrap_or(0),
        EE_UNITS_CK_TILE_Y => with_unit(a, |u| long(u.rts.mTileY)).unwrap_or(0),
        EE_UNITS_CK_COMPLEX_OF => o.complex().0 as i64,
        EE_UNITS_CK_DOMAINS => rec::with_unit_class(a, |_, cls| i64::from(cls.fields.mDomains)).unwrap_or(0),
        EE_UNITS_CK_UNIT_TYPE => rec::with_unit_class(a, |_, cls| ulong(cls.fields.mUnitType)).unwrap_or(0),
        EE_UNITS_CK_SET_PLANET => {
            with_unit_mut(a, |u| u.complex.mPlanetID = c as u16);
            0
        }
        _ => return None,
    };
    Some(v)
}

/// The answer of the store host's statement `op` (us_check.rs's and us_fill.rs's statements; units round 14: every
/// statement, the C++ host EEUnitStore.cpp deleted; None: an unknown op, 0).
pub(crate) fn us_view(
    op: i32,
    a: u64,
    b: i64,
    c: u64,
    out: Option<&mut crate::units::store::EeUnitRecord>,
) -> Option<i64> {
    use crate::units::us_check::*;
    use crate::units::us_fill::*;
    let o = U(a);
    let v = match op {
        EE_UNITS_US_FILL => {
            crate::units::us_fill::game::ee_units_store_fill(out.expect("EE_UNITS_US_FILL record"), a, b as u32, c);
            0
        }
        EE_UNITS_US_CHAIN_FIRST => crate::world::game_hooks::world_units_first() as i64,
        // `mTileNode->mNext` (an `RTSUnitLink`: `mNext`, then `mPrev`)
        EE_UNITS_US_CHAIN_NEXT => rec::tile_node_links(o.tile_node()).0 as i64,
        EE_UNITS_US_CHECKSUM => {
            // the virtual `GetChecksum`: `EEUnit`'s returns 0, `EEComplexUnit`'s is the cu body's
            if o.object_kind() >= crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
                i64::from(crate::units::cu_body::game::ee_units_cu_body(
                    EE_UNITS_CU_DO_GET_CHECKSUM,
                    a as usize as _,
                    b,
                    0,
                    0,
                ) as i32 as u32)
            } else {
                0
            }
        }
        EE_UNITS_US_ORDER_COUNT => crate::app::active_ffi::ee_app_active_list(0, &mut []) as i64,
        EE_UNITS_US_ORDER_ID => i64::from(crate::app::active_ffi::ee_app_active_at(0, b as usize)),
        EE_UNITS_US_TICK => {
            let t = WorldRead::begin();
            crate::world::WorldView::global(&t).and_then(|w| w.physics()).map_or(0, |p| ulong(p.get().mNumTicksDone))
        }
        EE_UNITS_US_EXIT => std::process::exit(3),
        EE_UNITS_US_F_ON_MAP => {
            let node = o.tile_node();
            i64::from(node != 0 && rec::tile_node_links(node).1 != 0)
        }
        EE_UNITS_US_B_IN_STORE => i64::from(o.in_store()),
        EE_UNITS_US_B_SET_IN_STORE => {
            o.set_in_store(b != 0);
            0
        }
        EE_UNITS_US_PLAYER => world_player(u64::try_from(b).ok().filter(|&i| i < 17)?) as i64,
        EE_UNITS_US_PLAYER_ID => crate::units::player::with_player(a, |pl| ulong(pl.rts.mPlayerID)).unwrap_or(0),
        EE_UNITS_US_PLAYER_RTS => a as i64,
        EE_UNITS_US_FIRST_UNIT => {
            crate::units::player::with_player(a, |pl| pl.objects.mFirstUnit.raw() as i64).unwrap_or(0)
        }
        EE_UNITS_US_NEXT_UNIT => o.next_unit() as i64,
        EE_UNITS_US_UNIT_PLAYER => {
            if o.object_kind() >= crate::units::kinds::EE_OBJECT_UNIT {
                o.player() as i64
            } else {
                0
            }
        }
        EE_UNITS_US_UNIT_ID => with_unit(a, |u| i64::from(low32(u.rts.mUnitID))).unwrap_or(0),
        EE_UNITS_US_F_OBJECT_KIND => i64::from(o.object_kind()),
        EE_UNITS_US_F_STATS => with_unit(a, |u| crate::ids::StatsHandle::opt_raw(u.unit.mStats) as i64).unwrap_or(0),
        EE_UNITS_US_F_LOCATION => bits(o.location(match b {
            0 => 0,
            1 => 1,
            _ => 2,
        })),
        EE_UNITS_US_F_FIELDS => match b {
            0 => o.rts() as i64,
            1 => o.uf() as i64,
            _ => o.cx() as i64,
        },
        EE_UNITS_US_B_RAW_PLAYER => o.player() as i64,
        EE_UNITS_US_B_ENEMY => {
            crate::units::player::with_player(a, |pl| pl.saved.mEnemies.get(b as usize).map(|&v| i64::from(low32(v))))
                .flatten()?
        }
        _ => return None,
    };
    Some(v)
}

/// `mGoalQueues[queue].mGoals[index]` of a unit (None past the queues; 0 past the goals)
fn goal_at(unit: u64, queue: i64, index: usize) -> Option<u64> {
    goals::with_queue(unit, queue as usize, |q| q.goal(index).unwrap_or(0))
}

/// The answer of `ee_units_wp_host`'s statement `op` (EEComplexUnit.cpp; waypoints.rs's and the path manager's
/// statements on the unit's goals) when the goal queues answer it (None: the game's host answers it).
pub(crate) fn wp_view(op: i32, unit: u64) -> Option<i64> {
    use crate::units::waypoints::*;
    Some(match op {
        EE_UNITS_WP_QUEUE_LENGTH => goals::queue_len(unit, 0)? as i64,
        EE_UNITS_WP_QUEUE_BACK => goal_at(unit, 0, goals::queue_len(unit, 0)?.wrapping_sub(1))? as i64,
        EE_UNITS_WP_REFRESH_GOALS => {
            goals::refresh_goals(unit);
            0
        }
        EE_UNITS_WP_REFRESH_ACTIVE_GOAL => {
            goals::refresh_active_goal(unit);
            0
        }
        // units round 18: the bounded path tiles are a Rust-owned array of the unit's record
        EE_UNITS_WP_CLEAR_BOUNDED => {
            with_unit_mut(unit, |u| u.complex.mBoundedPathTiles.clear());
            0
        }
        _ => return None,
    })
}

/// `kUnitCategoryBomb`
const CU_VIEW_CATEGORY_BOMB: u32 = 11;

/// The answer of `EEUpdateRead`'s read `code` (EEUnitUpdate.cpp) when it is a plain record read (None: the game's
/// host answers it).
pub(crate) fn upd_read_view((unit, class): (u64, u64), code: i32) -> Option<i64> {
    use crate::units::actions::*;
    use crate::units::update::*;
    let u = U(unit);
    Some(match code {
        EE_UNITS_UPD_R_FRAME => ulong(u.frame()),
        EE_UNITS_UPD_R_PHYSICS_MODEL => {
            i64::from(rec::with_class(class, |c| !c.links().mPhysicsModel.is_null()).unwrap_or(false))
        }
        EE_UNITS_UPD_R_MINE => i64::from(with_unit(unit, |u| u.complex.mMine.is_some()).unwrap_or(false)),
        EE_UNITS_UPD_R_MINE_RESOURCE_TYPE => rec::with_units(|units| {
            units
                .get_by_handle(unit)
                .and_then(|u| u.complex.mMine)
                .and_then(|id| units.get(id))
                .map_or(0, |m| ulong(m.unit.mResourceType))
        }),
        EE_UNITS_ACT_R_QUEUED_GOALS => i64::from(goals::queue_len(unit, 0)? > 1),
        EE_UNITS_ACT_R_DEATH_EFFECT => {
            i64::from(rec::with_class(class, |c| !c.links().mDeathEffect.is_null()).unwrap_or(false))
        }
        EE_UNITS_ACT_R_DEATH_SOUND => i64::from(rec::with_read(|t| {
            rec::unit_view(t, unit).and_then(|u| u.stats()).is_some_and(|s| !s.links().mDeathSound.is_null())
        })),
        EE_UNITS_ACT_R_BLOOD_STAIN => i64::from(rec::with_read(|t| {
            rec::unit_view(t, unit).and_then(|u| u.class()).is_some_and(|c| !c.links().mBloodStainEffect.is_null())
        })),
        EE_UNITS_ACT_R_HOME_BASE => i64::from(with_unit(unit, |u| u.complex.mHomeBase.is_some()).unwrap_or(false)),
        EE_UNITS_ACT_R_BOMBER => i64::from(
            crate::world::game_hooks::with_world(|w| {
                let proj_id = w.unit_classes().by_handle(class)?.links.mProjectileClass?;
                Some(w.class(proj_id)?.fields.mCategory == CU_VIEW_CATEGORY_BOMB)
            })
            .unwrap_or(false),
        ),
        _ => return None,
    })
}

/// The answer of `EEUpdateAct`'s operation `code` (EEUnitUpdate.cpp) when it is a record read or store or one Rust
/// call (None: the game's host does it); the C++ statement's answer (0 for a statement).
pub(crate) fn upd_act_view(
    ctx_ref: &mut crate::units::upd_entry::EeUnitsUpdateContext,
    code: i32,
    a: i64,
    b: i64,
) -> Option<i64> {
    use crate::units::actions::*;
    use crate::units::upd_split::*;
    use crate::units::update::*;
    {
        let u = U(ctx_ref.mUnit as u64);
        let unit = u.0;
        Some(match code {
            // units round 16: the goal's start time (its head record)
            EE_UNITS_ACT_GOAL_START_TIME => {
                crate::units::goal_obj::goal_set_start_time(
                    with_unit(unit, |x| x.complex.mGoalState.map_or(0, GoalId::to_raw)).unwrap_or(0),
                    game_time() as u32,
                );
                0
            }
            EE_UNITS_UPD_RELEASE_CONVERSION_EFFECT | EE_UNITS_ACT_RELEASE_CONVERSION_EFFECT => {
                body(EE_UNITS_CU_DO_RELEASE_CONVERSION_EFFECT, unit, 0, 0, 0)
            }
            EE_UNITS_ACT_RELEASE_HEAL_EFFECT => {
                crate::units::cu_small::game::ee_units_cu_small(
                    EE_UNITS_CU_S_DO_RELEASE_HEAL_EFFECT,
                    unit as usize as _,
                    std::ptr::null_mut(),
                    0,
                );
                0
            }
            EE_UNITS_ACT_SET_ANIMATION => {
                body(EE_UNITS_CU_DO_SET_ANIMATION, unit, a as i32 as i64, -1, i64::from(b != 0))
            }
            EE_UNITS_ACT_UPDATE_WATER_STATE => body(EE_UNITS_CU_DO_UPDATE_WATER_STATE, unit, 0, 0, 0),
            EE_UNITS_ACT_CLEAR_GOALS => body(EE_UNITS_CU_DO_CLEAR_GOALS, unit, a as i32 as i64, 0, 0),
            EE_UNITS_ACT_FLEE_AFTER_CALAMITY => body(EE_UNITS_CU_DO_FLEE_AFTER_CALAMITY, unit, 0, 0, 0),
            EE_UNITS_ACT_START_ACTION => body(EE_UNITS_CU_DO_START_ACTION, unit, a as u32 as i32 as i64, 0, 0),
            EE_UNITS_UPD_X_START_ACTION_OF => body(EE_UNITS_CU_DO_START_ACTION, a as u64, b as u32 as i32 as i64, 0, 0),
            EE_UNITS_ACT_DROP_PATH => {
                crate::units::waypoints::ee_units_waypoints_drop(unit);
                0
            }
            EE_UNITS_UPD_GOAL_QUEUES => {
                goals::ee_units_goal_queues_tick(unit);
                0
            }
            EE_UNITS_UPD_OPACITY_CHAIN | EE_UNITS_ACT_OPAQUE_CHAIN => {
                let mut f = [if code == EE_UNITS_ACT_OPAQUE_CHAIN { 1.0f32 } else { float(a) }, 0.0, 0.0];
                crate::units::uca_air::game::run_uca(
                    crate::units::uca_air::EE_UNITS_UCA_DO_OPACITY_CHAIN,
                    (0, unit),
                    &mut f,
                );
                0
            }
            EE_UNITS_UPD_X_OPEN_FRACTION => {
                let v = float(a);
                with_unit_mut(unit, |x| {
                    if x.complex.mOpenFraction != v {
                        x.complex.mOpenFraction = v;
                    }
                });
                0
            }
            EE_UNITS_UPD_X_CONTACT_HEADING => {
                bits(with_unit(unit, |x| x.complex.mInitialContactHeading).unwrap_or(0.0))
            }
            EE_UNITS_UPD_X_STORE_CONTACT_HEADING => {
                with_unit_mut(unit, |x| x.complex.mInitialContactHeading = float(a));
                0
            }
            EE_UNITS_UPD_X_UNIT => unit as i64,
            EE_UNITS_UPD_X_NEXT_PART_OF => uh(with_unit(a as u64, |x| x.complex.mNextPart).flatten()),
            EE_UNITS_UPD_X_CLEAR_HEALEE => {
                ctx_ref.mHealee = std::ptr::null_mut();
                0
            }
            EE_UNITS_UPD_X_DEATH_SOUND => {
                rec::with_unit_upgrade(unit, |upg| upg.links.mDeathSound.raw() as i64).unwrap_or(0)
            }
            _ => return None,
        })
    }
}

/// The answer of `ee_units_cls_cond_host`'s statement `op` (EEUnitAI.cpp; the trigger answers' and uai_cond.rs's
/// statements) when it is a plain record read or store or one Rust call (None: the game's host answers it).
pub(crate) fn cond_host_view(
    op: i32,
    a: u64,
    b: u64,
    c: i64,
    io: &mut crate::units::cls_condition::EeUnitsCondIo,
) -> Option<i64> {
    use crate::units::cls_condition::*;
    use crate::units::uai_cond::*;
    let u = U(a);
    let o = U(b);
    let behavior = || {
        let id = with_unit(a, |x| x.complex.mBehavior).flatten();
        crate::world::unit_fields::behavior_fields(id)
    };
    let traffic = || {
        let kind = rec::with_unit_class(a, |_, cls| long(cls.fields.mAirTrafficType)).unwrap_or(0);
        player_atc(u.player(), kind)
    };
    Some(match op {
        // units round 16 (fork C): the one-call statements
        EE_UNITS_COND_CONDITION_TARGET => {
            crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_CONDITION_TARGET, p(a), 0, 0, 0)
        }
        EE_UNITS_UAI_POP_BUILD_TARGET => {
            crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_POP_BUILD_TARGET, p(a), 0, 0, 0)
        }
        EE_UNITS_UAI_SELECT_TO_RELEASE => i64::from(crate::units::ucn_noted::ee_units_ucn_select_to_release(b, a)),
        EE_UNITS_UAI_ENEMIES_NEAR => i64::from(crate::units::ucn_noted::ee_units_ucn_gate_near(b, a, false)),
        EE_UNITS_UAI_PASSER_NEAR => i64::from(crate::units::ucn_noted::ee_units_ucn_gate_near(b, a, true)),
        EE_UNITS_UAI_TRAFFIC_QUEUE_LENGTH => traffic().map_or(0, |c| atc::host_queue_length(c, p(a)) as i64),
        EE_UNITS_UAI_REMOVE_PLANE => {
            if let Some(c) = traffic() {
                atc::host_remove_plane(c, p(a), p(b));
            }
            0
        }
        EE_UNITS_UAI_RETURNS_TO_CONTACT => i64::from(behavior().is_some_and(|bh| bh.mReturnsToInitialContactLocation)),
        // units round 15 (fork D): the class's volcano and sinking bodies (b the class)
        EE_UNITS_UAI_ERUPT_VOLCANO => i64::from(
            crate::units::uc_rest::game::call(crate::units::uc_rest::EE_UNITS_UC_DO_R_ERUPT_VOLCANO, (b, a), (0, 0, 0))
                != 0,
        ),
        EE_UNITS_UAI_HAS_SUNK => i64::from(
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_HAS_SUNK,
                (b, a),
                (0, 0, 0),
                None,
            ) != 0,
        ),
        EE_UNITS_UAI_CAN_TARGET_ENEMIES => i64::from(behavior().is_some_and(|bh| bh.mCanTargetEnemies)),
        EE_UNITS_UAI_CAN_FLEE => i64::from(behavior().is_some_and(|bh| bh.mCanFlee)),
        EE_UNITS_UAI_CAN_PURSUE => i64::from(behavior().is_some_and(|bh| bh.mCanPursuePastInitialContactLOS)),
        EE_UNITS_COND_IN_REACH => {
            let r = crate::units::u12a_small::game::ee_units_cu_tiny(
                EE_UNITS_CU_T_DO_IS_IN_REACH,
                a as usize as _,
                b as usize as _,
                0,
                0,
                0.0,
                0.0,
                0.0,
            );
            i64::from(r != 0)
        }
        EE_UNITS_COND_CAN_REACH => {
            let r = crate::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_CAN_REACH_UNIT,
                a as usize as _,
                b as usize as _,
                0,
            );
            i64::from(r != 0)
        }
        EE_UNITS_UAI_GOAL_KIND => i64::from(crate::units::goal_obj::goal_kind_at(b as usize)),
        EE_UNITS_UAI_GOAL_B1C => i64::from(crate::units::goal_obj::goal_b1c(b)),
        EE_UNITS_UAI_SEARCH_TIMER => long(with_unit(a, |x| x.complex.mTargetSearchTimer).unwrap_or(0)),
        EE_UNITS_UAI_CONTACT_HEADING => {
            io.f = with_unit(a, |x| x.complex.mInitialContactHeading).unwrap_or(0.0);
            0
        }
        EE_UNITS_UAI_CONTACT_LOCATION => {
            let loc = with_unit(a, |x| x.complex.mInitialContactLocation).unwrap_or_default();
            io.p = [loc.x, loc.y, loc.z];
            0
        }
        EE_UNITS_UAI_GOAL_STATE => with_unit(a, |x| x.complex.mGoalState.map_or(0, GoalId::to_raw) as i64).unwrap_or(0),
        EE_UNITS_UAI_ACTIVE_GOAL => {
            with_unit(a, |x| x.complex.mActiveGoal.map_or(0, GoalId::to_raw) as i64).unwrap_or(0)
        }
        EE_UNITS_UAI_ATTACK_OF => {
            io.f = rec::with_unit_stats(b, |s| s.mAttack).unwrap_or(0.0);
            0
        }
        EE_UNITS_UAI_CATEGORY => ulong(rec::with_unit_class(a, |_, cls| cls.fields.mCategory).unwrap_or(0)),
        EE_UNITS_UAI_AS_COMPLEX => {
            if b != 0 && o.object_kind() == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
                b as i64
            } else {
                0
            }
        }
        EE_UNITS_UAI_HAS_COMPUTER => i64::from(P(u.player()).has_computer()),
        EE_UNITS_UAI_HAS_HUMAN => i64::from(P(u.player()).has_human()),
        EE_UNITS_UAI_HAS_BLOCKING => i64::from(with_unit(a, |x| x.complex.mBlockingUnit.is_some()).unwrap_or(false)),
        EE_UNITS_UAI_IS_MELEE => i64::from(rec::with_unit_class(a, |_, cls| cls.fields.mIsMelee).unwrap_or(false)),
        EE_UNITS_UAI_VELOCITY => {
            io.f = with_unit(a, |x| x.complex.mVelocity).unwrap_or(0.0);
            0
        }
        EE_UNITS_UAI_COLLISION_COUNT => {
            io.f = with_unit(a, |x| x.complex.mCollisionResolutionCount).unwrap_or(0.0);
            0
        }
        EE_UNITS_UAI_CLEAR_COLLISION_COUNT => {
            with_unit_mut(a, |x| x.complex.mCollisionResolutionCount = 0.0);
            0
        }
        EE_UNITS_UAI_HERD => with_unit(a, |x| crate::ids::HerdHandle::opt_raw(x.complex.mHerd) as i64).unwrap_or(0),
        EE_UNITS_UAI_START_ACTION => body(EE_UNITS_CU_DO_START_ACTION, a, c as i32 as i64, 0, 0),
        EE_UNITS_UAI_ON_MAP => i64::from(o.tile_node() != 0),
        EE_UNITS_UAI_DISABLED => i64::from(with_unit(o.complex().0, |x| x.complex.mIsDisabled).unwrap_or(false)),
        EE_UNITS_UAI_PROTECTED => {
            let (dis, reason) =
                with_unit(o.complex().0, |x| (x.complex.mIsDisabled, x.complex.mDisabledReason)).unwrap_or((false, 0));
            i64::from(dis && (reason == 0x1a || reason == 0x1c))
        }
        EE_UNITS_UAI_SAME_PLAYER => i64::from(o.player() == u.player()),
        EE_UNITS_UAI_STANCE => ulong(P(u.player()).enemy_of(P(o.player()))),
        EE_UNITS_UAI_EXITING_ID => long(with_unit(a, |x| x.complex.mExitingUnitID).unwrap_or(0)),
        EE_UNITS_UAI_CLEARANCE => i64::from(with_unit(b, |x| x.complex.mIsClearanceGranted).unwrap_or(false)),
        EE_UNITS_UAI_SET_EXITING => {
            with_unit_mut(a, |x| x.complex.mExitingUnitID = c as i32);
            0
        }
        EE_UNITS_UAI_RESTART_SEARCH => {
            let interval = rec::with_unit_class(a, |_, cls| cls.fields.mTargetSearchInterval).unwrap_or(0);
            with_unit_mut(a, |x| x.complex.mTargetSearchTimer = interval);
            0
        }
        EE_UNITS_UAI_COMPLEX_OF => o.complex().0 as i64,
        _ => return None,
    })
}

/// `kUnitCategoryResource`
const CU_VIEW_CATEGORY_RESOURCE: u32 = 1;

thread_local! {
    /// `RepairPointers`' kept cargo (its local vector)
    /// `RepairPointers`' kept research (its local vector)
    static REPAIR_RESEARCH: std::cell::RefCell<Vec<crate::world::unit_fields::EeUnitsProductionEntry>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// the load's build queue entry's second (its scratch value)
    static LOAD_SECOND: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// the load's slot of the next held unit or unit variable (its scratch value)
    static LOAD_SLOT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static REPAIR_CARGO: std::cell::RefCell<Vec<Option<crate::ids::UnitId>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// `EEProductionEntry{technology, flag != 0}` (the host's EECuEntry)
fn production_entry(technology: i64, flag: i64) -> crate::world::unit_fields::EeUnitsProductionEntry {
    crate::world::unit_fields::EeUnitsProductionEntry { mTechnology: technology as i32, mFlag: i32::from(flag != 0) }
}

/// `USavedID(p)`: a saved id held in a pointer member (its low 32 bits)
fn saved_id<T>(p: *mut T) -> i64 {
    i64::from(p as usize as u32)
}

/// The answer of `ee_units_dop_host`'s statement `op` (EEComplexDoppelganger.cpp; dop_repair.rs's, dop_file.rs's,
/// dop_load.rs's and dop_more.rs's statements) when it is a plain record read or store or one Rust call (None: the
/// game's host answers it). `fields` is a doppelganger's record (`EeUnitsComplexDopFields::of`).
///
/// The answer of `ee_units_dop_host`'s statement `op` (dop_repair.rs's, dop_load.rs's, dop_file.rs's and
/// dop_more.rs's statements on the complex unit or doppelganger `unit`) when it is a plain record read or store or one
/// Rust call (None: the game's host answers it).
#[allow(clippy::unnecessary_cast)] // c_long/c_ulong are 32-bit on Windows, 64-bit on LP64
pub(crate) fn dop_view(op: i32, unit: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::units::dop_file::*;
    use crate::units::dop_load::*;
    use crate::units::dop_more::*;
    use crate::units::dop_repair::*;
    let u = U(unit);
    let o = U(a);
    let v = match op {
        // units round 16 (fork C): the old save's attack goal takes the unit as its attacker again
        EE_UNITS_DOP_SET_ATTACKER => {
            crate::combat::goal_attack::ee_combat_attack_set_field(a, 0, unit);
            0
        }
        // units round 16: a tech node's and its data's members
        EE_UNITS_DOP_NODE_DISALLOW => {
            rec::update_node(a, |n| n.mIsAllowed = false);
            0
        }
        EE_UNITS_DOP_NODE_KIND => long(rec::with_node_data(a, |d| d.fields.mKind).unwrap_or(0)),
        // the complex unit's
        EE_UNITS_DOP_COMMAND_IS_NULL => with_unit(unit, |x| i64::from(x.complex.mCommand.is_none())).unwrap_or(0),
        EE_UNITS_DOP_HAS_CLASS => with_unit(unit, |x| i64::from(x.unit.mUnitClass.is_some())).unwrap_or(0),
        // the cargo (units round 18: a Rust-owned array; RepairPointers' kept cargo a scratch list)
        EE_UNITS_DOP_BUILD_QUEUE_CLEAR => {
            with_unit_mut(unit, |x| x.complex.mBuildQueue.clear());
            0
        }
        EE_UNITS_DOP_SCRATCH_RESEARCH_CLEAR => {
            REPAIR_RESEARCH.with_borrow_mut(|v| v.clear());
            0
        }
        EE_UNITS_DOP_SCRATCH_RESEARCH_PUSH => {
            if let Some(entry) = with_unit(unit, |x| x.complex.mBuildQueue[b as usize]) {
                REPAIR_RESEARCH.with_borrow_mut(|v| v.push(entry));
            }
            0
        }
        EE_UNITS_DOP_BUILD_QUEUE_ASSIGN => {
            REPAIR_RESEARCH.with_borrow(|v| {
                with_unit_mut(unit, |x| {
                    x.complex.mBuildQueue.clear();
                    x.complex.mBuildQueue.extend_from_slice(v);
                });
            });
            0
        }
        // units round 18: the repair's statements that were one Rust call
        EE_UNITS_DOP_HAS_LOADED_ID => crate::units::player_lists::player_op(
            u.player(),
            crate::units::player_lists::EE_UNITS_LISTS_LOADED_IDS,
            crate::units::player_lists::ListOp::Has(b as u32 as u64),
        ) as i64,
        EE_UNITS_DOP_ADD_REPATROL => {
            crate::units::player_rest::game::ee_units_player_rest(
                p(u.player()),
                crate::units::player_rest::EE_UNITS_PLAYER_REST_ADD_TO_REPATROL,
                unit,
                0,
                0,
            );
            0
        }
        EE_UNITS_DOP_PLAYER_PATROL_GROUP => crate::units::player_body::game::ee_units_player_body(
            p(u.player()),
            crate::units::player_body::EE_UNITS_PLAYER_DO_PATROL_GROUP,
            u64::from(pending_ref(unit, |r| r.patrol_group)),
            0,
            0,
            0.0,
        ),
        EE_UNITS_DOP_MAKE_AREA_EFFECTS => body(EE_UNITS_CU_DO_MAKE_AREA_EFFECTS, unit, 0, 0, 0),
        EE_UNITS_DOP_REFERENCE => {
            crate::units::cu_fwd_view::unit_reference(a);
            0
        }
        EE_UNITS_DOP_CONTACTS_TAKE..=EE_UNITS_DOP_CONTACTS_ADD => {
            return crate::units::dop_contacts::restore_op(op, a, b, c)
        }
        // units round 18 (fork B): the statements that were one Rust call (the doppelganger's base bodies, the
        // goal queues, the fractions) or a plain store
        EE_UNITS_DOP_BASE_LOAD => crate::units::dm_dop::game::ee_units_dm_dop(
            crate::units::dm_dop::EE_UNITS_DM_DG_DO_LOAD,
            unit,
            p(a),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) as i32 as i64,
        EE_UNITS_DOP_BASE_SAVE => crate::units::dm_dop::game::ee_units_dm_dop(
            crate::units::dm_dop::EE_UNITS_DM_DG_DO_SAVE,
            unit,
            p(a),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) as i32 as i64,
        EE_UNITS_DOP_BASE_INITIALIZE => {
            crate::units::dm_dop::game::ee_units_dm_dop(
                crate::units::dm_dop::EE_UNITS_DM_DG_DO_INITIALIZE,
                unit,
                p(a),
                p(b as u64),
                p(c as u64),
            );
            0
        }
        EE_UNITS_DOP_BASE_INITIALIZE_COPY => {
            crate::units::dm_dop::game::ee_units_dm_dop(
                crate::units::dm_dop::EE_UNITS_DM_DG_DO_INITIALIZE_COPY,
                unit,
                p(a),
                p(b as u64),
                p(c as u64),
            );
            0
        }
        EE_UNITS_DOPX_BASE_CLEAR => {
            crate::units::dm_dop::game::ee_units_dm_dop(
                crate::units::dm_dop::EE_UNITS_DM_DG_DO_CLEAR,
                unit,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            0
        }
        EE_UNITS_DOPX_BASE_REPAIR => crate::units::dm_dop::game::ee_units_dm_dop(
            crate::units::dm_dop::EE_UNITS_DM_DG_DO_REPAIR_POINTERS,
            unit,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) as i32 as i64,
        EE_UNITS_DOP_GOAL_QUEUE_CLEAR => {
            goals::clear_queue(unit, b as usize);
            0
        }
        EE_UNITS_DOP_FIRST_QUEUE_POP_BACK => {
            goals::pop_delete_queue(unit, 0, false);
            0
        }
        EE_UNITS_DOP_SET_FRAME => {
            u.set_frame(b as u32);
            0
        }
        // the seen unit's virtual IsFoundation (a complex unit's mIsFoundation)
        EE_UNITS_DOP_SEEN_IS_FOUNDATION => crate::units::cu_fwd_view::is_foundation(a),
        // units round 18 (fork B): the units of saved ids through the world (game_hooks.rs)
        EE_UNITS_DOP_CITIZEN_RESOLVE => {
            let saved = pending_ref(unit, |r| r.citizen_build_queue.get(b as usize).copied().unwrap_or(0));
            let resolved = crate::world::game_hooks::world_unit(saved);
            let id = rec::unit_id(resolved);
            with_unit_mut(unit, |x| x.complex.mCitizenBuildQueue[b as usize] = id);
            0
        }
        EE_UNITS_DOP_HELD_RESOLVE => {
            let saved = pending_ref(unit, |r| r.held_units.get(b as usize).copied().unwrap_or(0));
            let resolved = crate::world::game_hooks::world_complex(saved);
            let id = rec::unit_id(resolved);
            with_unit_mut(unit, |x| x.complex.mHeldUnits[b as usize] = id);
            0
        }
        EE_UNITS_DOP_WORLD_COMPLEX => crate::world::game_hooks::world_complex(b as u32 as u32) as i64,
        EE_UNITS_DOP_IS_WORLD_UNIT => i64::from(crate::world::game_hooks::world_unit(b as u32 as u32) == unit),
        EE_UNITS_DOP_GATHERED_LINK => {
            crate::world::game_hooks::world_eeunit(pending_ref(unit, |p| p.gathered_resource)) as i64
        }
        EE_UNITS_DOP_MINE_LINK => crate::world::game_hooks::world_eeunit(pending_ref(unit, |p| p.mine)) as i64,
        EE_UNITS_DOP_LAST_RESOURCE_LINK => {
            crate::world::game_hooks::world_eeunit(pending_ref(unit, |p| p.last_resource)) as i64
        }
        EE_UNITS_DOP_HAS_GHOSTS => i64::from(crate::save_versions::EESaveHasGhosts(b as u32, c as u32)),
        EE_UNITS_DOP_HAS_LIVE_STATE => i64::from(crate::save_versions::EESaveHasLiveState(b as u32, c as u32)),
        EE_UNITS_DOP_HAS_RUNNING_STATE => i64::from(crate::save_versions::EESaveHasRunningState(b as u32, c as u32)),
        EE_UNITS_DOPX_FREE => {
            crate::units::dm_body::game::ee_units_dm_body(crate::units::dm_body::EE_UNITS_DM_DO_FREE, p(unit), 0, 0, 0);
            0
        }
        EE_UNITS_DOP_CITIZEN_QUEUE_CLEAR => {
            with_unit_mut(unit, |u| {
                u.complex.mCitizenBuildQueue.clear();
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.citizen_build_queue.clear();
                }
            });
            0
        }
        EE_UNITS_DOP_CITIZEN_COUNT => with_unit(unit, |x| x.complex.mCitizenBuildQueue.len() as i64).unwrap_or(0),
        EE_UNITS_DOP_CITIZEN_REFERENCE => {
            let target = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCitizenBuildQueue[b as usize]))
            });
            crate::units::cu_fwd_view::unit_reference(target);
            0
        }
        EE_UNITS_DOP_IGNORED_TARGETS_CLEAR => {
            with_unit_mut(unit, |x| x.complex.mIgnoredTargets.clear());
            0
        }
        EE_UNITS_DOP_CARGO_CLEAR => {
            with_unit_mut(unit, |u| {
                u.complex.mCargo.clear();
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.cargo.clear();
                }
            });
            0
        }
        EE_UNITS_DOP_SCRATCH_CARGO_CLEAR => {
            REPAIR_CARGO.with_borrow_mut(|v| v.clear());
            0
        }
        EE_UNITS_DOP_SCRATCH_CARGO_PUSH => {
            REPAIR_CARGO.with_borrow_mut(|v| v.push(rec::unit_id(a)));
            0
        }
        EE_UNITS_DOP_CARGO_ASSIGN => {
            REPAIR_CARGO.with_borrow(|v| {
                with_unit_mut(unit, |x| {
                    x.complex.mCargo.clear();
                    x.complex.mCargo.extend_from_slice(v);
                });
            });
            0
        }
        EE_UNITS_DOP_HAS_CARGO_SELF => i64::from(rec::with_units(|units| {
            let self_id = units.id_of_handle(unit);
            self_id.is_some() && units.get_by_handle(a).is_some_and(|x| x.complex.mCargo.contains(&self_id))
        })),
        EE_UNITS_DOP_HAS_CARGO_ID => i64::from(rec::with_units(|units| {
            let Some(uid) = units.get_by_handle(unit).map(|x| x.rts.mUnitID) else { return false };
            units.get_by_handle(a).and_then(|o_u| o_u.pending_load_refs()).is_some_and(|r| r.cargo.contains(&uid))
        })),
        EE_UNITS_DOP_START_ACTION => body(EE_UNITS_CU_DO_START_ACTION, unit, b as i32 as i64, 0, 0),
        EE_UNITS_DOP_SET_PATROL_GROUP => {
            with_unit_mut(unit, |x| x.complex.mPatrolGroup = PatrolGroupId::from_raw(a));
            0
        }
        EE_UNITS_DOP_SET_CURRENT_RESEARCH => {
            with_unit_mut(unit, |x| x.complex.mCurrentResearch = b as i32);
            0
        }
        EE_UNITS_DOP_SET_PREVIOUS_PART => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mPreviousPart = id);
            0
        }
        EE_UNITS_DOP_SET_NEXT_PART => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mNextPart = id);
            0
        }
        EE_UNITS_DOP_SET_HOME_BASE => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mHomeBase = id);
            0
        }
        EE_UNITS_DOP_SET_CONTAINER => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mContainer = id);
            0
        }
        EE_UNITS_DOP_SET_GATHERED_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mGatheredResource = id);
            0
        }
        EE_UNITS_DOP_SET_LAST_RESOURCE_FIELD => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mLastResource = id);
            0
        }
        EE_UNITS_DOP_SET_LAST_ATTACKER => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mLastAttacker = id);
            0
        }
        EE_UNITS_DOP_SET_OWNER => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mOwner = id);
            0
        }
        EE_UNITS_DOP_SET_MINE => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mMine = id);
            0
        }
        EE_UNITS_DOP_SET_HOLDER => {
            let id = rec::unit_id(a);
            with_unit_mut(unit, |x| x.complex.mHolder = id);
            0
        }
        EE_UNITS_DOP_SET_BEHAVIOR => {
            let beh = crate::world::unit_fields::behavior_id_from_handle(a);
            with_unit_mut(unit, |x| x.complex.mBehavior = beh);
            0
        }
        EE_UNITS_DOP_SET_HERD => {
            with_unit_mut(unit, |x| x.complex.mHerd = crate::ids::HerdHandle::from_u64(a));
            0
        }
        EE_UNITS_DOP_HELD_COUNT => with_unit(unit, |x| x.complex.mHeldUnits.len() as i64).unwrap_or(0),
        EE_UNITS_DOP_HELD_ERASE => {
            with_unit_mut(unit, |x| {
                x.complex.mHeldUnits.remove(b as usize);
            });
            0
        }
        EE_UNITS_DOP_BOUNDED_PATH_TILES_CLEAR => {
            with_unit_mut(unit, |x| x.complex.mBoundedPathTiles.clear());
            0
        }
        EE_UNITS_DOP_BOUNDED_PATH_TILES_PUSH => {
            with_unit_mut(unit, |x| {
                x.complex
                    .mBoundedPathTiles
                    .push(crate::world::unit_fields::EeUnitsTilePoint { mX: b as i32, mY: c as i32 });
            });
            0
        }
        EE_UNITS_DOP_SET_HELD => {
            rec::with_units_mut(|units| {
                let id = if a == 0 { None } else { units.id_of_handle(a) };
                if let Some(x) = units.get_by_handle_mut(unit) {
                    x.complex.mHeldUnits[b as usize] = id;
                }
            });
            0
        }
        EE_UNITS_DOP_HELD_AT => rec::with_units(|units| {
            units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mHeldUnits[b as usize]))
        }) as i64,
        EE_UNITS_DOP_GOAL_QUEUE_COUNT => goals::unit_queues(unit).len() as i64,
        EE_UNITS_DOP_GOAL_COUNT => goals::queue_len(unit, b as usize)? as i64,
        EE_UNITS_DOP_GOAL_AT => goal_at(unit, b, c as usize)? as i64,
        EE_UNITS_DOP_FIRST_QUEUE_BACK => goal_at(unit, 0, goals::queue_len(unit, 0)?.wrapping_sub(1))? as i64,
        EE_UNITS_DOP_GOAL_KIND => i64::from(crate::units::goal_obj::goal_kind_at(a as usize)),
        EE_UNITS_DOP_CARGO_COUNT => {
            rec::with_unit(unit, |u| u.pending_load_refs().map_or(0, |r| r.cargo.len()) as i64).unwrap_or(0)
        }
        EE_UNITS_DOP_CARGO_ID => i64::from(pending_ref(unit, |r| r.cargo[b as usize])),
        EE_UNITS_DOP_COMMAND_TYPE | EE_UNITS_DOP_COMMAND_KIND => u.command_type(),
        EE_UNITS_DOP_PHYSICS_ACTION => with_unit(unit, |x| ulong(x.complex.mCurrentPhysicsAction)).unwrap_or(0),
        EE_UNITS_DOP_SET_PHYSICS_ACTION => {
            with_unit_mut(unit, |x| x.complex.mCurrentPhysicsAction = b as i32 as u32);
            0
        }
        EE_UNITS_DOP_PATROL_IS_UNSET => i64::from(pending_ref(unit, |p| p.patrol_group) == u32::MAX),
        EE_UNITS_DOP_PATROL_GROUP => {
            with_unit(unit, |x| x.complex.mPatrolGroup.map_or(0, PatrolGroupId::to_raw) as i64).unwrap_or(0)
        }
        EE_UNITS_DOP_PATROL_REFERENCE => {
            let pg = with_unit(unit, |x| x.complex.mPatrolGroup.map_or(0, PatrolGroupId::to_raw)).unwrap_or(0);
            crate::units::patrol_group::reference(pg);
            0
        }
        EE_UNITS_DOP_PREVIOUS_PART_ID => i64::from(pending_ref(unit, |p| p.previous_part)),
        EE_UNITS_DOP_NEXT_PART_ID => i64::from(pending_ref(unit, |p| p.next_part)),
        EE_UNITS_DOP_HOME_BASE_ID => i64::from(pending_ref(unit, |p| p.home_base)),
        EE_UNITS_DOP_CONTAINER_ID => i64::from(pending_ref(unit, |p| p.container)),
        EE_UNITS_DOP_LAST_ATTACKER_ID => i64::from(pending_ref(unit, |p| p.last_attacker)),
        EE_UNITS_DOP_OWNER_ID => i64::from(pending_ref(unit, |p| p.owner)),
        EE_UNITS_DOP_HOLDER_ID => i64::from(pending_ref(unit, |p| p.holder)),
        EE_UNITS_DOP_BEHAVIOR_ID => i64::from(pending_ref(unit, |p| p.behavior)),
        EE_UNITS_DOP_OWNER_IS_UNSET => {
            let owner = pending_ref(unit, |p| p.owner);
            i64::from(owner == u32::MAX || owner == 0)
        }
        EE_UNITS_DOP_MINE_IS_UNSET => i64::from(pending_ref(unit, |p| p.mine) == u32::MAX),
        EE_UNITS_DOP_HOLDER_IS_UNSET => i64::from(pending_ref(unit, |p| p.holder) == u32::MAX),
        EE_UNITS_DOP_TRANSPORT_CAPACITY => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mTransportCapacity)).unwrap_or(0)
        }
        EE_UNITS_DOP_CURRENT_RESEARCH => with_unit(unit, |x| long(x.complex.mCurrentResearch)).unwrap_or(0),
        EE_UNITS_DOP_SET_PRODUCTION_TIME => {
            with_unit_mut(unit, |x| x.complex.mProductionTime = b as i32);
            0
        }
        EE_UNITS_DOP_BUILD_QUEUE_COUNT => u.queue_len() as i64,
        EE_UNITS_DOP_BUILD_QUEUE_TECH => long(u.queue_entry(b as u64).mTechnology),
        EE_UNITS_DOP_NUM_TURRET_ANGLES => with_unit(unit, |x| long(x.complex.mNumTurretAngles)).unwrap_or(0),
        EE_UNITS_DOP_TURRET_ANGLE => with_unit(unit, |x| bits(x.complex.mTurretAngles[b as usize])).unwrap_or(0),
        EE_UNITS_DOP_HAS_TURRET_ANGLES => {
            with_unit(unit, |x| i64::from(!x.complex.mTurretAngles.is_empty())).unwrap_or(0)
        }
        // units round 22: RepairPointers' new angles (were the C++'s sRepairTurrets, new float[] and delete[])
        // units round 22 (were the C++ host's): a build goal's technology, the behaviours' table (ee_data's)
        EE_UNITS_DOP_BUILD_TECH => {
            use crate::units::rust_goal::EE_UNITS_GOAL_BUILD_FIELDS;
            let goal = a as usize as *const crate::units::goal_obj::EeUnitsGoalBase;
            crate::units::goal_calls::ee_units_goal_field(EE_UNITS_GOAL_BUILD_FIELDS, goal, 1) as i32 as i64
        }
        EE_UNITS_DOP_BEHAVIOR_GET => {
            ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, b as u32 as usize) as usize
                as i64
        }
        EE_UNITS_DOP_DEFAULT_BEHAVIOR => {
            ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, 5) as usize as i64
        }
        EE_UNITS_DOP_SCRATCH_TURRETS_NEW => {
            REPAIR_TURRETS.with_borrow_mut(|v| {
                v.clear();
                v.resize(b as usize, 0.0);
            });
            0
        }
        EE_UNITS_DOP_SCRATCH_TURRET_SET => {
            REPAIR_TURRETS.with_borrow_mut(|v| v[b as usize] = f32::from_bits(c as u32));
            0
        }
        EE_UNITS_DOP_TURRETS_DELETE => {
            with_unit_mut(unit, |x| x.complex.mTurretAngles.clear());
            0
        }
        EE_UNITS_DOP_TURRETS_ASSIGN => {
            let angles = REPAIR_TURRETS.with_borrow_mut(std::mem::take);
            with_unit_mut(unit, |x| x.complex.mTurretAngles = angles);
            0
        }
        EE_UNITS_DOP_SET_TURRET_ANGLE => {
            with_unit_mut(unit, |x| x.complex.mTurretAngles[b as usize] = f32::from_bits(c as u32));
            0
        }
        EE_UNITS_DOP_HIT_POINTS => with_unit(unit, |x| long(x.unit.mHitPoints)).unwrap_or(0),
        EE_UNITS_DOP_IS_BUILT => with_unit(unit, |x| i64::from(x.complex.mIsBuilt)).unwrap_or(0),
        EE_UNITS_DOP_BEHAVIOR => {
            with_unit(unit, |x| crate::world::unit_fields::behavior_handle(x.complex.mBehavior) as i64).unwrap_or(0)
        }
        EE_UNITS_DOP_CLASS_BEHAVIOR => {
            rec::with_unit_class(unit, |_, cls| crate::world::unit_fields::behavior_handle(cls.links.mBehavior) as i64)
                .unwrap_or(0)
        }
        EE_UNITS_DOP_HAS_PLAYER => i64::from(u.player() != 0),
        EE_UNITS_DOP_SET_WEAPON_TAG_POINT => {
            with_unit_mut(unit, |x| x.complex.mWeaponTagPoint = b as i32 as u32);
            0
        }
        EE_UNITS_DOP_NUM_AREA_EFFECTS => with_unit(unit, |x| ulong(x.complex.mNumAreaEffects)).unwrap_or(0),
        EE_UNITS_DOP_SET_NUM_AREA_EFFECTS => {
            with_unit_mut(unit, |x| x.complex.mNumAreaEffects = b as u32);
            0
        }
        EE_UNITS_DOP_REFRESH_GOALS => {
            goals::refresh_goals(unit);
            0
        }
        EE_UNITS_DOP_REFRESH_ACTIVE_GOAL => {
            goals::refresh_active_goal(unit);
            0
        }
        EE_UNITS_DOP_CLASS_ROTTING_TIME => {
            rec::with_unit_class(unit, |_, cls| long(cls.fields.mRottingTime)).unwrap_or(0)
        }
        EE_UNITS_DOP_ROTTING_AWAY_TIME => with_unit(unit, |x| long(x.complex.mRottingAwayTime)).unwrap_or(0),
        EE_UNITS_DOP_SET_ROTTING_AWAY_TIME => {
            with_unit_mut(unit, |x| x.complex.mRottingAwayTime = b as i32);
            0
        }
        EE_UNITS_DOP_DELETABLE_FROM_CLASS => {
            let del = rec::with_unit_class(unit, |_, cls| cls.fields.mIsDeletable).unwrap_or(false);
            with_unit_mut(unit, |x| x.complex.mIsDeletable = del);
            0
        }
        EE_UNITS_DOP_CATEGORY => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_DOP_RESOURCE_AMOUNT => with_unit(unit, |x| long(x.unit.mResourceAmount)).unwrap_or(0),
        EE_UNITS_DOP_SET_RESOURCE_AMOUNT => {
            with_unit_mut(unit, |x| x.unit.mResourceAmount = b as i32);
            0
        }
        EE_UNITS_DOP_SET_GATHERED_RESOURCE => body(EE_UNITS_CU_DO_SET_GATHERED_RESOURCE, unit, a as i64, 0, 0),
        EE_UNITS_DOP_SET_LAST_RESOURCE => body(EE_UNITS_CU_DO_SET_LAST_RESOURCE, unit, a as i64, 0, 0),
        EE_UNITS_DOP_LINK_USABLE => {
            with_unit(a, |x| i64::from(x.rts.mUnitID != 0 || x.unit.mResourceType != CU_VIEW_RESOURCE_NONE))
                .unwrap_or(0)
        }
        // dop_load.rs's live state
        EE_UNITS_DOP_SET_ANIMATION_FRACTION => {
            with_unit_mut(unit, |x| x.complex.mAnimationFraction = f32::from_bits(b as u32));
            0
        }
        EE_UNITS_DOP_SET_NEXT_FRAME => {
            with_unit_mut(unit, |x| x.complex.mNextFrame = b as i32);
            0
        }
        EE_UNITS_DOP_SET_COLLISION_RADIUS => {
            with_unit_mut(unit, |x| x.complex.mCollisionRadius = f32::from_bits(b as u32));
            0
        }
        EE_UNITS_DOP_SET_PUSH_VELOCITY_X => {
            with_unit_mut(unit, |x| x.complex.mPushVelocityX = f32::from_bits(b as u32));
            0
        }
        EE_UNITS_DOP_SET_PUSH_VELOCITY_Y => {
            with_unit_mut(unit, |x| x.complex.mPushVelocityY = f32::from_bits(b as u32));
            0
        }
        EE_UNITS_DOP_SET_F24C => {
            with_unit_mut(unit, |x| x.complex.mF24C = f32::from_bits(b as u32));
            0
        }
        EE_UNITS_DOP_SET_AI_STATE => {
            with_unit_mut(unit, |x| x.complex.mAIState = b as i32);
            0
        }
        EE_UNITS_DOP_SET_NEXT_TRIGGER_TIME => {
            with_unit_mut(unit, |x| x.complex.mNextTriggerTime = b as u32);
            0
        }
        EE_UNITS_DOP_SET_FLIGHT_TIME => {
            with_unit_mut(unit, |x| x.complex.mFlightTime = b as i32);
            0
        }
        EE_UNITS_DOP_SET_LAST_HIT_POINTS => {
            with_unit_mut(unit, |x| x.complex.mLastHitPoints = b as i32);
            0
        }
        EE_UNITS_DOP_SET_GARRISON_COUNT => {
            with_unit_mut(unit, |x| x.complex.mGarrisonCount = b as i32);
            0
        }
        EE_UNITS_DOP_SET_POWER => {
            with_unit_mut(unit, |x| x.complex.mPower = b as i32);
            0
        }
        // the seen unit `a`'s (a doppelganger's Initialize)
        EE_UNITS_DOP_SEEN_IS_RESOURCE => {
            rec::with_unit_class(a, |_, cls| i64::from(cls.fields.mCategory == CU_VIEW_CATEGORY_RESOURCE)).unwrap_or(0)
        }
        EE_UNITS_DOP_SEEN_COMPLEX => o.complex().0 as i64,
        EE_UNITS_DOP_SEEN_IS_BUILT => with_unit(a, |x| i64::from(x.complex.mIsBuilt)).unwrap_or(0),
        EE_UNITS_DOP_HALF_SIZE => {
            rec::with_unit_class(a, |_, cls| bits(cls.fields.mTileSize as f32 * 0.5)).unwrap_or(0)
        }
        EE_UNITS_DOP_SEEN_TILE => with_unit(a, |x| long(if b == 0 { x.rts.mTileX } else { x.rts.mTileY })).unwrap_or(0),
        EE_UNITS_DOP_ADD_STRANDED => {
            crate::units::player_lists::player_op(
                u.player(),
                crate::units::player_lists::EE_UNITS_LISTS_STRANDED,
                crate::units::player_lists::ListOp::Add(unit),
            );
            0
        }
        EE_UNITS_DOPX_FINISH_FRACTIONS => {
            let (max_hit_points, flight_time, power) =
                rec::with_unit_stats(unit, |s| (s.mMaxHitPoints, s.mFlightTime, s.mPower)).unwrap_or((0, 0, 0));
            let garrison_capacity = rec::with_unit_class(unit, |_, cls| cls.fields.mGarrisonCapacity).unwrap_or(0);
            let input =
                crate::units::unit_load::EeUnitsFinishLoadIn { max_hit_points, flight_time, garrison_capacity, power };
            with_unit_mut(unit, |x| crate::units::unit_load::finish_fractions(&mut x.complex, &input));
            0
        }
        EE_UNITS_DOP_FOUNDATION_OF => {
            let is_f = crate::units::cu_fwd_view::is_foundation(a) != 0;
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mIsFoundation = is_f);
            0
        }
        EE_UNITS_DOPX_ADD_TO_TILES => {
            let (seen, tx, ty) = crate::units::obj_fields::with_doppelganger(unit, |d| {
                (d.base.mUnit.raw() as u64, d.complex.mTileX as i64, d.complex.mTileY as i64)
            })
            .unwrap_or((0, 0, 0));
            let airport = rec::with_unit_class(seen, |_, cls| cls.fields.mUnitType == 66).unwrap_or(false); // kUnitTypeAirport
            crate::units::dm_body::game::ee_units_dm_body(
                crate::units::dm_body::EE_UNITS_DM_DO_ADD_TO_TILES,
                p(unit),
                tx,
                ty,
                i64::from(airport),
            );
            0
        }
        // units round 18 (fork B): the complex doppelganger's transformation, a record member now
        EE_UNITS_DOP_LOAD_TRANSFORMATION => {
            let mut xform =
                crate::units::obj_fields::with_doppelganger(unit, |d| d.complex.mTransformation).unwrap_or_default();
            ee_data::value_codecs::transform_load(&mut xform, ee_base::fs::CppFile(p(a)));
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTransformation = xform);
            0
        }
        EE_UNITS_DOP_SAVE_TRANSFORMATION => {
            let xform =
                crate::units::obj_fields::with_doppelganger(unit, |d| d.complex.mTransformation).unwrap_or_default();
            ee_data::value_codecs::transform_save(&xform, ee_base::fs::CppFile(p(a)));
            0
        }
        EE_UNITS_DOP_TRANSFORMATION_OF => {
            let xform = o.transform();
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTransformation = xform);
            0
        }
        EE_UNITS_DOP_IDENTITY => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| {
                d.complex.mTransformation = ee_base::math::types::GeTransformation::IDENTITY;
            });
            0
        }
        EE_UNITS_DOP_SET_POSITION => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| {
                let m = &mut d.complex.mTransformation.m;
                m[0][3] = f32::from_bits(b as u32);
                m[1][3] = f32::from_bits(c as u32);
                m[2][3] = f32::from_bits(a as i64 as u32);
            });
            0
        }
        EE_UNITS_DOP_COPY_TRANSFORMATION => {
            if let Some(xform) = crate::units::obj_fields::with_doppelganger(a, |d| d.complex.mTransformation) {
                crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTransformation = xform);
            }
            0
        }
        // the doppelganger's record
        EE_UNITS_DOP_PACK_RESOURCE => {
            let amt = with_unit(a, |x| x.unit.mResourceAmount).unwrap_or(0);
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| {
                d.complex.mPackedHitPoints = amt | 0x8000_0000u32 as i32;
            });
            0
        }
        EE_UNITS_DOP_PACK_HIT_POINTS => {
            let hp = with_unit(a, |x| x.unit.mHitPoints).unwrap_or(0);
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mPackedHitPoints = hp);
            0
        }
        EE_UNITS_DOP_MARK_BUILT => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| {
                d.complex.mPackedHitPoints |= 0x8000_0000u32 as i32;
            });
            0
        }
        EE_UNITS_DOP_FRAME_OF => {
            let frame = o.frame();
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mFrame = frame);
            0
        }
        EE_UNITS_DOP_ANIMATION_OF => {
            let anim = with_unit(a, |x| x.complex.mAnimation).unwrap_or(0);
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mAnimation = anim);
            0
        }
        EE_UNITS_DOP_SCALE_OF => {
            let scale = o.scale();
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mScale = scale);
            0
        }
        EE_UNITS_DOP_SCALE_OF_CLASS => {
            let scale = rec::with_unit_class(a, |_, cls| cls.fields.mScale).unwrap_or(0.0);
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mScale = scale);
            0
        }
        EE_UNITS_DOP_FRAME_ZERO | EE_UNITS_DOPX_ZERO_FRAME => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mFrame = 0);
            0
        }
        EE_UNITS_DOP_ANIMATION_ZERO | EE_UNITS_DOPX_ZERO_ANIMATION => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mAnimation = 0);
            0
        }
        EE_UNITS_DOP_NOT_FOUNDATION | EE_UNITS_DOPX_NOT_FOUNDATION => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mIsFoundation = false);
            0
        }
        EE_UNITS_DOP_SET_TILE_X => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTileX = b as i32);
            0
        }
        EE_UNITS_DOP_SET_TILE_Y => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTileY = b as i32);
            0
        }
        EE_UNITS_DOPX_TILE_X_OFF => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTileX = -10000);
            0
        }
        EE_UNITS_DOPX_TILE_Y_OFF => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mTileY = -10000);
            0
        }
        EE_UNITS_DOPX_ZERO_SCALE => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mScale = 0.0);
            0
        }
        EE_UNITS_DOPX_CLEAR_MODEL => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| {
                d.complex.mModel = crate::world::unit_class_fields::GraphicObjectHandle::NONE;
            });
            0
        }
        EE_UNITS_DOPX_ZERO_HIT_POINTS => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| d.complex.mPackedHitPoints = 0);
            0
        }
        EE_UNITS_DOPX_HAS_MODEL => i64::from(
            crate::units::obj_fields::with_doppelganger(unit, |d| !d.complex.mModel.is_null()).unwrap_or(false),
        ),
        EE_UNITS_DOPX_SET_MODEL => {
            crate::units::obj_fields::with_doppelganger_mut(unit, |d| {
                d.complex.mModel = crate::world::unit_class_fields::GraphicObjectHandle::from_raw(a as usize);
            });
            0
        }
        EE_UNITS_DOPX_MODEL_SAVED_ID => {
            let ptr = crate::units::obj_fields::with_doppelganger(unit, |d| d.complex.mModel.as_ptr())
                .unwrap_or(std::ptr::null_mut());
            saved_id(ptr.cast::<std::ffi::c_void>())
        }
        _ => return None,
    };
    Some(v)
}

/// The answer of `EEUnitSaveOperation`'s statement `op` (EEComplexDoppelganger.cpp; dop_save.rs's and dop_load.rs's
/// statements on the complex unit `unit`) when it is a plain record read or store or one Rust call (None: the game's
/// callback answers it).
pub(crate) fn save_view(
    unit: u64,
    op: i32,
    index: u32,
    io: &mut crate::units::unit_save::EeUnitsUnitSaveIo,
) -> Option<i32> {
    use crate::units::dop_load::*;
    use crate::units::dop_save::*;
    use crate::units::unit_load::EE_UNITS_UNIT_LOAD_SET;
    if let Some(v) = crate::units::dop_contacts::load_op(unit, op, index, io.i) {
        if op == EE_UNITS_UNIT_LOAD_GET {
            io.i = v;
        }
        return Some(0);
    }
    match op {
        EE_UNITS_DOPS_TURRET_ANGLE => {
            io.f = rec::with_unit(unit, |u| u.complex.mTurretAngles[index as usize]).unwrap_or(0.0)
        }
        EE_UNITS_DOPS_GOAL_QUEUE_COUNT => io.i = goals::unit_queues(unit).len() as i64,
        EE_UNITS_DOPS_HAS_HERD => io.i = rec::with_unit(unit, |u| i64::from(u.complex.mHerd.is_some())).unwrap_or(0),
        // units round 18: the citizen queue and the ignored targets are owned Vecs
        EE_UNITS_DOPS_CITIZEN_QUEUE_SIZE => {
            io.i = rec::with_unit(unit, |u| u.complex.mCitizenBuildQueue.len() as i64).unwrap_or(0)
        }
        EE_UNITS_DOPS_CITIZEN_VALID => {
            io.i = rec::with_units(|units| {
                let target_id = units.get_by_handle(unit)?.complex.mCitizenBuildQueue[index as usize]?;
                Some(i64::from(units.get(target_id)?.rts.mIsValid))
            })
            .unwrap_or(0)
        }
        EE_UNITS_DOPS_CITIZEN_ID => {
            io.i = rec::with_units(|units| {
                let target_id = units.get_by_handle(unit)?.complex.mCitizenBuildQueue[index as usize]?;
                Some(ulong(units.get(target_id)?.rts.mUnitID))
            })
            .unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_COUNT => {
            io.i = rec::with_unit(unit, |u| u.complex.mIgnoredTargets.len() as i64).unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_TILE_X => {
            io.i = rec::with_unit(unit, |u| long(u.complex.mIgnoredTargets[index as usize].mTileX)).unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_TILE_Y => {
            io.i = rec::with_unit(unit, |u| long(u.complex.mIgnoredTargets[index as usize].mTileY)).unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_FROM_X => {
            io.i = rec::with_unit(unit, |u| long(u.complex.mIgnoredTargets[index as usize].mFromX)).unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_FROM_Y => {
            io.i = rec::with_unit(unit, |u| long(u.complex.mIgnoredTargets[index as usize].mFromY)).unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_UNIT_ID => {
            io.i = rec::with_unit(unit, |u| ulong(u.complex.mIgnoredTargets[index as usize].mUnitID)).unwrap_or(0)
        }
        EE_UNITS_DOPS_IGNORED_TIME => {
            io.i = rec::with_unit(unit, |u| ulong(u.complex.mIgnoredTargets[index as usize].mTime)).unwrap_or(0)
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_CITIZEN_QUEUE_CLEAR => {
            rec::with_unit_mut(unit, |u| {
                u.complex.mCitizenBuildQueue.clear();
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.citizen_build_queue.clear();
                }
            });
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_CITIZEN_QUEUE_PUSH => {
            rec::with_unit_mut(unit, |u| {
                u.complex.mCitizenBuildQueue.push(None);
                u.pending_load_refs_mut().citizen_build_queue.push(io.i as u32);
            });
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_BUILD_QUEUE_CLEAR => {
            rec::with_unit_mut(unit, |u| u.complex.mBuildQueue.clear());
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_BUILD_QUEUE_SECOND => LOAD_SECOND.set(io.i as u32),
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_BUILD_QUEUE_PUSH => {
            rec::with_unit_mut(unit, |u| {
                u.complex.mBuildQueue.push(crate::world::unit_fields::EeUnitsProductionEntry {
                    mTechnology: io.i as i32,
                    mFlag: LOAD_SECOND.get() as i32,
                });
            });
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_HELD_RESIZE => {
            let len = io.i as i32 as usize;
            rec::with_unit_mut(unit, |u| {
                u.complex.mHeldUnits.resize(len, None);
                u.pending_load_refs_mut().held_units.resize(len, 0);
            });
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_SLOT => LOAD_SLOT.set(io.i as usize),
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_HELD_UNIT => {
            rec::with_unit_mut(unit, |u| u.pending_load_refs_mut().held_units[LOAD_SLOT.get()] = io.i as u32);
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_UNIT_VARIABLE => {
            rec::with_unit_mut(unit, |u| u.complex.mUnitVariables[LOAD_SLOT.get()] = io.i as i32);
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_CARGO_CLEAR => {
            rec::with_unit_mut(unit, |u| {
                u.complex.mCargo.clear();
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.cargo.clear();
                }
            });
        }
        EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_CARGO_PUSH => {
            rec::with_unit_mut(unit, |u| u.pending_load_refs_mut().cargo.push(io.i as u32));
        }
        EE_UNITS_DOPS_HAS_CLASS => io.i = rec::with_unit(unit, |u| i64::from(u.unit.mUnitClass.is_some())).unwrap_or(0),
        EE_UNITS_DOPS_CLASS_SCALE => io.f = rec::with_unit_class(unit, |_, c| c.fields.mScale).unwrap_or(0.0),
        EE_UNITS_DOPS_HAS_LAST_ATTACKER => {
            io.i = rec::with_unit(unit, |u| i64::from(u.complex.mLastAttacker.is_some())).unwrap_or(0)
        }
        EE_UNITS_DOPS_CLEAR_LAST_ATTACKER => {
            rec::with_unit_mut(unit, |u| u.complex.mLastAttacker = None);
        }
        EE_UNITS_DOPS_HAS_OWNER => io.i = rec::with_unit(unit, |u| i64::from(u.complex.mOwner.is_some())).unwrap_or(0),
        EE_UNITS_DOPS_CLEAR_OWNER => {
            rec::with_unit_mut(unit, |u| u.complex.mOwner = None);
        }
        EE_UNITS_DOPS_START_ACTION => {
            body(EE_UNITS_CU_DO_START_ACTION, unit, io.i as u32 as i32 as i64, 0, 0);
        }
        EE_UNITS_UNIT_LOAD_GET if index == EE_UNITS_UNIT_LOAD_GET_TURRET_COUNT => {
            io.i = rec::with_unit(unit, |u| {
                if u.complex.mTurretAngles.is_empty() {
                    0
                } else {
                    long(u.complex.mNumTurretAngles)
                }
            })
            .unwrap_or(0)
        }
        EE_UNITS_UNIT_LOAD_GET if index == EE_UNITS_UNIT_LOAD_GET_TURRET_ANGLE => {
            io.f = rec::with_unit(unit, |u| u.complex.mTurretAngles[io.i as usize]).unwrap_or(0.0)
        }
        _ => return None,
    }
    Some(0)
}
