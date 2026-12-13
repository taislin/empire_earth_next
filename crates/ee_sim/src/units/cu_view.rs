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
use crate::units::cu_records::Query;
use crate::units::cu_small::*;
use crate::units::cu_world::*;
use crate::units::eu_body::{EE_UNITS_EU_DO_MOVE_TO, EE_UNITS_EU_DO_SET_HIT_POINTS};
use crate::units::goals;
use crate::units::rec;
use crate::units::u12a_small::*;
use crate::units::uc_is::{EE_UNITS_UC_IS_AIR_BASE, EE_UNITS_UC_IS_TRANSPORT};
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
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

use crate::ids::{GoalId, PatrolGroupId};
use crate::units::rec::{with_unit, with_unit_mut};

/// A unit object's records, by its handle.
#[derive(Clone, Copy)]
struct U(u64);

impl U {
    /// Resolve and assign a unit link against the same arena. A null or
    /// missing target clears the link. Self-links are valid.
    fn set_link(
        self,
        target: u64,
        field: impl FnOnce(&mut EeUnitsComplexUnitFields) -> &mut Option<crate::ids::UnitId>,
    ) -> i64 {
        if self.0 != 0 {
            rec::with_units_mut(|units| {
                let id = if target == 0 { None } else { units.id_of_handle(target) };
                if let Some(dst) = units.get_by_handle_mut(self.0) {
                    *field(&mut dst.complex) = id;
                }
            });
        }
        0
    }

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
        crate::world::game_hooks::with_world_mut(|w| {
            let pid = if player == 0 {
                None
            } else if let Some(id) = w.player_id_of_addr(player as usize) {
                Some(id)
            } else if let Some(id) = w.player_by_handle(player).and_then(crate::world::Player::player_id) {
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
    /// `mTileNode`
    fn tile_node(self) -> u64 {
        with_unit(self.0, |u| crate::ids::TileNodeHandle::opt_u64(u.rts.mTileNode)).unwrap_or(0)
    }
    /// `mObjectKind`
    fn object_kind(self) -> u8 {
        with_unit(self.0, |u| u.rts.mObjectKind.mValue).unwrap_or(0)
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
    /// `mComplexUnit`
    fn complex(self) -> U {
        U(rec::with_units(|units| units.get_by_handle(self.0).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit))))
    }
    /// `mBuildQueue.size()`
    fn queue_len(self) -> u64 {
        with_unit(self.0, |u| u.complex.mBuildQueue.len() as u64).unwrap_or(0)
    }
    /// `mBuildQueue[i]`
    fn queue_entry(self, i: u64) -> crate::world::unit_fields::EeUnitsProductionEntry {
        with_unit(self.0, |u| u.complex.mBuildQueue[i as usize]).unwrap_or_default()
    }
    /// `mCommand ? mCommand->mType : 0`
    fn command_type(self) -> i64 {
        crate::units::goal_obj::with_world_read(|t| {
            crate::units::rec::unit_view(t, self.0).map_or(0, |u| i64::from(u.command_type()))
        })
    }
    /// `mGoalState` (0: none) and its `mKind`
    fn goal_kind(self) -> Option<u8> {
        crate::world::game_hooks::with_world(|w| {
            let goal = rec::unit_in(w, self.0)?.complex.mGoalState?.to_raw();
            (goal != 0).then(|| crate::units::goal_obj::goal_kind_at_in(w, goal as usize))
        })
    }
    /// `mPhysicalModel.GetLocation()`'s x, y, z (the transformation's last column)
    fn location(self, i: usize) -> f32 {
        with_unit(self.0, |u| u.physical_model.location.m[i][3]).unwrap_or(0.0)
    }
}

/// `a->mPlayer->mEnemies[b->mPlayer->GetPlayerID()]` of two units (the players' records in place)
pub(crate) fn units_enemy_state(a: u64, b: u64) -> u32 {
    crate::world::game_hooks::with_world(|w| Query::Stance(b).get(w, a) as u32)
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

/// The answer of `ee_units_cu_host`'s statement `op` when it is a plain record read or store (None: the game's
/// host answers it).
///
/// # Safety
/// As the host's: `unit` is the live complex unit of the body (0 for the pool's statements), `a` the statement's
/// object, on the simulation thread inside the C++ member that handed over the unit.
pub(crate) unsafe fn cu_view(op: i32, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::cu_records::{Access, Statement};
    // Decode before borrowing. Calls into goals, media or the host must remain
    // outside this branch so that a callback can freely re-enter the world.
    if let Some(access) = (Statement { op, unit, a, b, c }).decode() {
        return Some(match access {
            Access::Read(handle, query) => crate::world::game_hooks::with_world(|w| query.get(w, handle)),
            Access::Write(handle, change) => crate::world::game_hooks::with_world_mut(|w| change.apply(w, handle)),
        });
    }
    let u = U(unit);
    let o = U(a);
    // the host's `theClass`: the class `a`, else the unit's
    let with_the_class = |f: fn(&crate::world::UnitClass) -> i64| -> i64 {
        crate::world::game_hooks::with_world(|w| {
            let cls = if op == EE_UNITS_CU_CLASS_TABLE {
                w.class(crate::ids::ClassId::new(u16::try_from(b as i32).ok()?))?
            } else if a != 0 {
                w.unit_classes().by_handle(a)?
            } else {
                w.class(rec::unit_in(w, unit)?.unit.mUnitClass?)?
            };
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
        EE_UNITS_CU_COMMAND_TYPE | EE_UNITS_CU_COMMAND_KIND => u.command_type(),
        EE_UNITS_CU_PM_FRAME => long(u.frame() as i32),
        EE_UNITS_CU_DUMP_FRAME => ulong(u.frame()),
        EE_UNITS_CU_PLAYER => u.player() as i64,
        EE_UNITS_CU_HAS_PLAYER => i64::from(u.player() != 0),
        EE_UNITS_CU_LOCATION_X => bits(u.location(0)),
        EE_UNITS_CU_LOCATION_Y => bits(u.location(1)),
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
        EE_UNITS_CU_GOAL_IS_BUILD => i64::from(u.goal_kind() == Some(CU_VIEW_GOAL_BUILD_REPAIR)),
        EE_UNITS_CU_GOAL_KIND => i64::from(u.goal_kind()?),
        EE_UNITS_CU_BEHAVIOR => {
            with_unit(unit, |x| crate::world::unit_fields::behavior_handle(x.complex.mBehavior) as i64).unwrap_or(0)
        }
        EE_UNITS_CU_SET_BEHAVIOR => {
            let beh = crate::world::unit_fields::behavior_id_from_handle(a);
            with_unit_mut(unit, |x| x.complex.mBehavior = beh);
            0
        }
        // the Rust calls the C++ statements forwarded to
        EE_UNITS_CU_T_IN_REACH => i64::from(crate::combat::cg_query::cgq_in_reach(unit, a)),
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
        EE_UNITS_CU_PLAYER_AT => player_handles(Some(usize::from(b as u16)).filter(|&i| i < 17)?).0 as i64,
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
        // units round 18: the held units, unit variables and bounded path tiles are Rust-owned arrays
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
        EE_UNITS_CU_HELD_DEREFERENCE
        | EE_UNITS_CU_BUILD_TARGET_DEREFERENCE
        | EE_UNITS_CU_CITIZEN_FRONT_DEREFERENCE
        | EE_UNITS_CU_CARGO_DEREFERENCE_AT => {
            // Resolve the link before releasing it: the last reference can invoke game code.
            let target = rec::with_units(|units| {
                let Some(x) = units.get_by_handle(unit) else { return 0 };
                let cx = &x.complex;
                let link = match op {
                    EE_UNITS_CU_HELD_DEREFERENCE => cx.mHeldUnits[b as usize],
                    EE_UNITS_CU_BUILD_TARGET_DEREFERENCE => cx.mCitizenBuildQueue[b as usize],
                    EE_UNITS_CU_CITIZEN_FRONT_DEREFERENCE => cx.mCitizenBuildQueue[0],
                    _ => cx.mCargo[b as usize],
                };
                units.handle_of_opt(link)
            });
            crate::units::cu_fwd_view::unit_dereference(target);
            0
        }
        EE_UNITS_CU_CLASS_TABLE => with_the_class(|cls| cls.as_handle() as i64),
        // the map's tiles (the units on one: snapshot cursor over `Tile::units`)
        EE_UNITS_CU_MAP_TILE => map_tile(b, c),
        EE_UNITS_CU_TILE_TERRAIN => rec::with_tile_mut(a, |t| i64::from(t.terrain_type())).unwrap_or(0),
        EE_UNITS_CU_TILE_LEVEL => rec::with_tile_mut(a, |t| i64::from(t.ai_value())).unwrap_or(0),
        EE_UNITS_CU_UNIT_COMPLEX => U(a).complex().0 as i64,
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
        // through the unit's mComplexUnit (GetChecksum's, the dump's)
        EE_UNITS_CU_COMMAND_OR_ZERO => u.complex().command_type(),
        EE_UNITS_CU_CHECKSUM_LOCATION => bits(u.complex().location(match b {
            0 => 0,
            1 => 1,
            _ => 2,
        })),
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
        // the other unit `a`'s
        EE_UNITS_CU_PART_AIR_TRAFFIC_TYPE => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mAirTrafficType)).unwrap_or(0)
        }
        EE_UNITS_CU_PART_UNIT_TYPE | EE_UNITS_CU_UNIT_UNIT_TYPE => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mUnitType as i32)).unwrap_or(0)
        }
        EE_UNITS_CU_OTHER_CLASS => rec::unit_class_handle(a) as i64,
        EE_UNITS_CU_UNIT_WEIGHT | EE_UNITS_CU_UNIT_POPULATION_COST => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mWeight)).unwrap_or(0)
        }
        EE_UNITS_CU_UNIT_CATEGORY => rec::with_unit_class(a, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_CU_UNIT_DOMAINS => rec::with_unit_class(a, |_, cls| i64::from(cls.fields.mDomains)).unwrap_or(0),
        EE_UNITS_CU_UNIT_CRUISE_ALTITUDE => {
            rec::with_unit_class(a, |_, cls| bits(cls.fields.mCruiseAltitude)).unwrap_or(0)
        }
        EE_UNITS_CU_UNIT_TILE_SIZE | EE_UNITS_CUM_TILE_SIZE_OF => {
            rec::with_unit_class(a, |_, cls| long(cls.fields.mTileSize)).unwrap_or(0)
        }
        // the players'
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
        // UnitClassUpgrade (mStats) reads via World::upgrades.
        EE_UNITS_CUM_STATS_SCALE => {
            f[0] = rec::with_unit_stats(unit, |s| s.mScale).unwrap_or(0.0);
            0
        }
        EE_UNITS_CU_STATS_AREA_TEMPLATE => {
            long(rec::with_unit_stats(unit, |s| s.mAreaEffectTemplates.get(b as usize).copied()).flatten()?)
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

/// `kActionIdle`, `kMovementAir`, `kResourceNone`
const CU_VIEW_ACTION_IDLE: u32 = 5000;
const CU_VIEW_MOVEMENT_AIR: u8 = 1;
const CU_VIEW_RESOURCE_NONE: u32 = 0;

/// Resolve a player slot before invoking any game or computer-player callback.
fn player_handles(index: usize) -> (u64, u64) {
    crate::world::game_hooks::with_world(|w| {
        crate::ids::PlayerId::from_index(index)
            .and_then(|id| w.player(id))
            .map_or((0, 0), |p| (p.as_handle(), p.objects.mComputerPlayer.raw() as u64))
    })
}

/// The answer of `ee_units_eu_host`'s statement `op` (EEUnit.cpp; the statements of eu_hit.rs and eu_body.rs) when
/// it is a plain record read or store (None: the game's host answers it).
pub(crate) fn eu_view(
    hit: &mut crate::combat::EeCombatHitPointsOut,
    op: i32,
    unit: u64,
    a: u64,
    b: i64,
    c: i64,
) -> Option<i64> {
    use crate::units::eu_body::*;
    use crate::units::eu_hit::*;
    let u = U(unit);
    let o_handle = if a != 0 { a } else { unit };
    let edit = |change: UnitEdit| {
        crate::world::game_hooks::with_world_mut(|w| change.apply_in(w, unit));
        0
    };
    let v = match op {
        // EECPUnitsOnDealt(gWorld.mPlayers[b]->mComputerPlayer, c, unit): the per-unit interface's hit event
        // (player/tech round 8; was EECPNextUnits.cpp's)
        EE_UNITS_EU_ON_DEALT => {
            let (_, cp) = player_handles(b as usize);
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
        EE_UNITS_EU_HIT_BADLY_HURT => i64::from(hit.badly_hurt),
        EE_UNITS_EU_HIT_NEW_POINTS => i64::from(hit.hit_points),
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
        EE_UNITS_EU_HIT_FORMULA => {
            let input = crate::combat::EeCombatHitPointsIn {
                hit_points: b as i32,
                damage: c as i32,
                max_hit_points: rec::with_unit_stats(unit, |s| s.mMaxHitPoints).unwrap_or(0),
            };
            *hit = crate::combat::captured::ee_combat_hit_points_captured(&input);
            0
        }
        EE_UNITS_EU_SET_TILE => edit(UnitEdit::Tile(b as u32, c as u32)),
        EE_UNITS_EU_SET_HIT_POINTS => edit(UnitEdit::HitPoints(b as i32)),
        EE_UNITS_EU_SET_RESOURCE_AMOUNT => edit(UnitEdit::ResourceAmount(b as i32)),
        EE_UNITS_EU_TAKE_RESOURCE => edit(UnitEdit::TakeResource(b as i32)),
        EE_UNITS_EU_CLEAR_TARGET_SEARCH_TIMER => edit(UnitEdit::ClearTargetSearchTimer),
        EE_UNITS_EU_CLEAR_FLIGHT_TIME => edit(UnitEdit::ClearFlightTime),
        EE_UNITS_EU_KEEP_COLLISION_COUNT => edit(UnitEdit::KeepCollisionCount),
        EE_UNITS_EU_CLEAR_COLLISION_COUNT => edit(UnitEdit::ClearCollisionCount),
        _ => {
            return crate::world::game_hooks::with_world(|w| {
                let units = w.units();
                let u = rec::unit_in(w, unit);
                let other = || if a == 0 { u } else { rec::unit_in(w, a) };
                let cx = || units.get(u?.unit.mComplexUnit?);
                let other_cx = || units.get(other()?.unit.mComplexUnit?);
                let class = || w.class(u?.unit.mUnitClass?);
                let other_class = || w.class(other()?.unit.mUnitClass?);
                let upgrade = || w.upgrade(crate::ids::StatsHandle::opt_u64(u?.unit.mStats));
                let player = || w.player(u?.rts.mPlayer?);
                let player_handle = || rec::player_handle_in(w, u.and_then(|x| x.rts.mPlayer));
                let tile = || w.map()?.tile(i64::from(b as u32), i64::from(c as u32));
                let v = match op {
                    EE_UNITS_EU_TILE_VISIBLE => i64::from(
                        tile()
                            .zip(player())
                            .is_some_and(|(t, p)| t.visibility(p.raw_id() as usize) > 0 || p.rts.mSeesAll),
                    ),
                    EE_UNITS_EU_COMPLEX => units.handle_of_opt(u.and_then(|x| x.unit.mComplexUnit)) as i64,
                    EE_UNITS_EU_IN_CINEMATIC => {
                        crate::world::WorldView::from_world(w).map_or(0, |v| i64::from(v.fields().get().mInCinematic))
                    }
                    EE_UNITS_EU_MAP_TILE_EXISTS => i64::from(tile().is_some()),
                    EE_UNITS_EU_TERRAIN_OF => other()
                        .and_then(|x| w.map()?.tile_at_pos(x.rts.mTile?))
                        .map_or(0, |t| i64::from(t.terrain_type())),
                    EE_UNITS_EU_PREVIOUS_PART => units.handle_of_opt(cx().and_then(|x| x.complex.mPreviousPart)) as i64,
                    EE_UNITS_EU_NO_PREVIOUS_PART => i64::from(cx().is_none_or(|x| x.complex.mPreviousPart.is_none())),
                    EE_UNITS_EU_ON_MAP => i64::from(other().is_some_and(|x| x.rts.mTileNode.is_some())),
                    EE_UNITS_EU_HAS_TILE_NODE => i64::from(u.is_some_and(|x| x.rts.mTileNode.is_some())),
                    EE_UNITS_EU_SHOWS_DAMAGE => i64::from(
                        u.is_none_or(|x| x.rts.mTileNode.is_none()) || cx().is_some_and(|x| x.complex.mIsBuilt),
                    ),
                    EE_UNITS_EU_IS_ENEMY | EE_UNITS_EU_ENEMY_OF => {
                        let theirs = other().and_then(|x| w.player(x.rts.mPlayer?));
                        i64::from(player().zip(theirs).is_some_and(|(mine, theirs)| {
                            (op == EE_UNITS_EU_ENEMY_OF || !std::ptr::eq(mine, theirs))
                                && mine.saved.mEnemies[theirs.raw_id() as usize] != 0
                        }))
                    }
                    EE_UNITS_EU_SAME_PLAYER => {
                        i64::from(player_handle() == rec::player_handle_in(w, other().and_then(|x| x.rts.mPlayer)))
                    }
                    EE_UNITS_EU_OWNER => units.handle_of_opt(other_cx().and_then(|x| x.complex.mOwner)) as i64,
                    EE_UNITS_EU_COMPLEX_OF => units.handle_of_opt(other().and_then(|x| x.unit.mComplexUnit)) as i64,
                    EE_UNITS_EU_IS_IDLE => {
                        let action = crate::ids::ActionHandle::opt_u64(cx().and_then(|x| x.complex.mCommand));
                        i64::from(crate::units::script::action_kind_in(&w.scripts, action) == Some(CU_VIEW_ACTION_IDLE))
                    }
                    EE_UNITS_EU_NUM_PLAYERS => {
                        crate::world::WorldView::from_world(w).map_or(0, |v| ulong(v.rts().get().mNumPlayers))
                    }
                    EE_UNITS_EU_FIRST_PLAYER_ID => {
                        crate::ids::PlayerId::new(0).and_then(|id| w.player(id)).map_or(0, |p| ulong(p.rts.mPlayerID))
                    }
                    EE_UNITS_EU_IS_CURRENT_PLAYER => {
                        i64::from(player_handle() == crate::world::WorldView::from_world(w)?.current_player()?.handle())
                    }
                    EE_UNITS_EU_HAS_MAP => {
                        crate::world::WorldView::from_world(w).map_or(0, |v| i64::from(!v.rts().get().mMap.is_null()))
                    }
                    EE_UNITS_EU_TILE => {
                        u.and_then(|x| w.map()?.tile_at_pos(x.rts.mTile?)).map_or(0, |t| t.as_handle() as i64)
                    }
                    EE_UNITS_EU_CONTAINER => {
                        units.handle_of_opt(rec::unit_in(w, a).and_then(|x| x.complex.mContainer)) as i64
                    }
                    EE_UNITS_EU_COMPLEX_CATEGORY => {
                        cx().and_then(|x| w.class(x.unit.mUnitClass?)).map_or(0, |k| ulong(k.fields.mCategory))
                    }
                    EE_UNITS_EU_TARGET_SEARCH_TIMER => cx().map_or(0, |x| long(x.complex.mTargetSearchTimer)),
                    EE_UNITS_EU_AMMUNITION => cx().map_or(0, |x| ulong(x.complex.mAmmunition)),
                    EE_UNITS_EU_FLIGHT_TIME => cx().map_or(0, |x| long(x.complex.mFlightTime)),
                    EE_UNITS_EU_PLAYER_ID => player().map_or(0, |p| ulong(p.rts.mPlayerID)),
                    EE_UNITS_EU_IS_BUILT_OF => i64::from(other_cx().is_some_and(|x| x.complex.mIsBuilt)),
                    EE_UNITS_EU_REGIONS_SIZE => w
                        .map()
                        .filter(|m| m.unit_regions_handle() == a as usize)
                        .and_then(|m| m.unit_regions_ref())
                        .map_or(0, |r| i64::from(r.size())),
                    EE_UNITS_EU_HAS_DEATH_SOUND => i64::from(upgrade().is_some_and(|s| !s.links.mDeathSound.is_null())),
                    EE_UNITS_EU_CARRIES => i64::from(upgrade().is_some_and(|s| s.fields.mCarryAmount > 0)),
                    EE_UNITS_EU_FULL_HEALTH_OF => i64::from(other().is_some_and(|x| {
                        w.upgrade(crate::ids::StatsHandle::opt_u64(x.unit.mStats))
                            .is_some_and(|s| x.unit.mHitPoints == s.fields.mMaxHitPoints)
                    })),
                    EE_UNITS_EU_HIT_POINTS => u.map_or(0, |x| long(x.unit.mHitPoints)),
                    EE_UNITS_EU_HAS_SPARKS => {
                        class().map_or(0, |cls| i64::from(!cls.links.mImpactSparksEffect.is_null()))
                    }
                    EE_UNITS_EU_HAS_BLOOD => {
                        class().map_or(0, |cls| i64::from(!cls.links.mImpactBloodEffect.is_null()))
                    }
                    EE_UNITS_EU_HAS_DEATH_EFFECT => {
                        class().map_or(0, |cls| i64::from(!cls.links.mDeathEffect.is_null()))
                    }
                    EE_UNITS_EU_DAMAGE_EFFECT => class().map_or(0, |cls| cls.links.mDamageEffect.raw() as i64),
                    EE_UNITS_EU_TILE_X => other().map_or(0, |x| long(x.rts.mTileX)),
                    EE_UNITS_EU_CATEGORY => class().map_or(0, |cls| ulong(cls.fields.mCategory)),
                    EE_UNITS_EU_UNIT_TYPE => class().map_or(0, |cls| ulong(cls.fields.mUnitType)),
                    EE_UNITS_EU_CLASS_TILE_SIZE => class().map_or(0, |cls| long(cls.fields.mTileSize)),
                    EE_UNITS_EU_CLASS_INACTIVE => class().map_or(0, |cls| i64::from(cls.fields.mIsInactive)),
                    EE_UNITS_EU_HAS_INFLUENCE => class().map_or(0, |cls| i64::from(cls.fields.mInfluence != 0)),
                    EE_UNITS_EU_CLASS_HIDES => class().map_or(0, |cls| {
                        let k = &cls.fields;
                        i64::from(
                            k.mIsObstacle
                                && k.mDomains & CU_VIEW_MOVEMENT_AIR == 0
                                && !k.mIsProjectile
                                && k.mMaxVelocity == 0.0,
                        )
                    }),
                    EE_UNITS_EU_RESOURCE_AMOUNT => u.map_or(0, |x| long(x.unit.mResourceAmount)),
                    EE_UNITS_EU_RESOURCE_AMOUNT_OF => other().map_or(0, |x| long(x.unit.mResourceAmount)),
                    EE_UNITS_EU_RESOURCE_TYPE_OF => other().map_or(0, |x| ulong(x.unit.mResourceType)),
                    EE_UNITS_EU_CATEGORY_OF => other_class().map_or(0, |cls| ulong(cls.fields.mCategory)),
                    EE_UNITS_EU_UNIT_TYPE_OF => other_class().map_or(0, |cls| long(cls.fields.mUnitType as i32)),
                    EE_UNITS_EU_TILE_SIZE_OF => other_class().map_or(0, |cls| long(cls.fields.mTileSize)),
                    EE_UNITS_EU_HIT_POINTS_OF => other().map_or(0, |x| long(x.unit.mHitPoints)),
                    _ => return None,
                };
                Some(v)
            })
        }
    };
    Some(v)
}

/// The answer of the unit host's eu_more.rs statement `op` (EEUnit.cpp; eu_more.rs's and eu_describe.rs's statements)
/// when it is a plain record read or store (None: the game's host answers it).
///
pub(crate) fn eum_view(op: i32, unit: u64, a: u64, b: i64) -> Option<i64> {
    use crate::units::eu_more::*;

    let edit = match op {
        EE_UNITS_EUM_GAME_TIME => return Some(game_time()),
        EE_UNITS_EUM_SET_PLAYER => {
            U(unit).set_player(a);
            return Some(0);
        }
        EE_UNITS_EUM_AS_UNIT
        | EE_UNITS_EUM_HIT_POINTS_OF
        | EE_UNITS_EUM_HAS_COMPLEX
        | EE_UNITS_EUM_CATEGORY_OF
        | EE_UNITS_EUM_LAST_ATTACKER => {
            return Some(crate::world::game_hooks::with_world(|w| match op {
                EE_UNITS_EUM_AS_UNIT => rec::unit_in(w, a)
                    .filter(|x| x.rts.mObjectKind.mValue >= crate::units::kinds::EE_OBJECT_UNIT)
                    .map_or(0, |_| a as i64),
                EE_UNITS_EUM_HIT_POINTS_OF => rec::unit_in(w, a).map_or(0, |x| long(x.unit.mHitPoints)),
                EE_UNITS_EUM_HAS_COMPLEX => {
                    i64::from(rec::unit_in(w, unit).is_some_and(|x| x.unit.mComplexUnit.is_some()))
                }
                EE_UNITS_EUM_CATEGORY_OF => rec::unit_in(w, a)
                    .and_then(|x| w.class(x.unit.mUnitClass?))
                    .map_or(0, |k| ulong(k.fields.mCategory)),
                EE_UNITS_EUM_LAST_ATTACKER => {
                    w.units().handle_of_opt(rec::unit_in(w, unit).and_then(|x| x.complex.mLastAttacker)) as i64
                }
                _ => unreachable!(),
            }))
        }
        EE_UNITS_EUM_ZERO_HIT_POINTS => UnitEdit::HitPoints(0),
        EE_UNITS_EUM_SET_HIT_POINTS_FIELD => UnitEdit::HitPoints(b as i32),
        EE_UNITS_EUM_COPY_RESOURCE_TYPE => UnitEdit::CopyResourceType(a),
        EE_UNITS_EUM_COPY_RESOURCE_AMOUNT => UnitEdit::CopyResourceAmount(a),
        EE_UNITS_EUM_ZERO_RESOURCE_AMOUNT => UnitEdit::ResourceAmount(0),
        EE_UNITS_EUM_RESOURCE_TYPE_NONE => UnitEdit::ClearResourceType,
        EE_UNITS_EUM_SET_CLASS => UnitEdit::Class(a),
        EE_UNITS_EUM_CLEAR_CLASS => UnitEdit::Class(0),
        EE_UNITS_EUM_SET_COMPLEX_SELF => UnitEdit::ComplexSelf,
        EE_UNITS_EUM_CLEAR_COMPLEX => UnitEdit::ClearComplex,
        EE_UNITS_EUM_CLEAR_HIDDEN => UnitEdit::ClearHidden,
        EE_UNITS_EUM_CLEAR_STATS => UnitEdit::ClearStats,
        EE_UNITS_EUM_SET_LAST_ATTACKER => UnitEdit::LastAttacker(a),
        EE_UNITS_EUM_CX_ZERO_DISABLED_REASON => UnitEdit::ClearDisabledReason,
        EE_UNITS_EUM_SET_OBJECT_KIND => UnitEdit::ObjectKind(b as u8),
        EE_UNITS_EUM_SET_INVALID => UnitEdit::Invalidate,
        _ => return None,
    };
    crate::world::game_hooks::with_world_mut(|w| edit.apply_in(w, unit));
    Some(0)
}

// Only arena operations run under the exclusive borrow. Combat, capture and AI
// callbacks may re-enter the world and must run after releasing it.
#[derive(Clone, Copy)]
enum UnitEdit {
    Tile(u32, u32),
    HitPoints(i32),
    ResourceAmount(i32),
    TakeResource(i32),
    CopyResourceType(u64),
    CopyResourceAmount(u64),
    ClearResourceType,
    Class(u64),
    ComplexSelf,
    ClearComplex,
    ClearHidden,
    ClearStats,
    LastAttacker(u64),
    ClearDisabledReason,
    ObjectKind(u8),
    Invalidate,
    ClearTargetSearchTimer,
    ClearFlightTime,
    KeepCollisionCount,
    ClearCollisionCount,
}

impl UnitEdit {
    fn apply_in(self, w: &mut crate::World, unit: u64) {
        let Some(id) = rec::unit_id_in(w, unit) else { return };
        // Resolve sources before borrowing the destination, including a self-copy.
        let source = match self {
            Self::CopyResourceType(a) | Self::CopyResourceAmount(a) => {
                rec::unit_in(w, a).map(|x| (x.unit.mResourceType, x.unit.mResourceAmount)).unwrap_or_default()
            }
            _ => (0, 0),
        };
        let attacker = if let Self::LastAttacker(a) = self { rec::unit_id_in(w, a) } else { None };
        let class = if let Self::Class(a) = self { w.unit_classes().id_of_handle(a) } else { None };
        let pos = if let Self::Tile(x, y) = self {
            w.map()
                .and_then(|m| m.tile(i64::from(x), i64::from(y)))
                .map(|_| crate::ids::TilePos::new(x as u16, y as u16))
        } else {
            None
        };
        let Some(u) = w.units_mut().get_mut(id) else { return };
        match self {
            Self::Tile(..) => u.rts.mTile = pos,
            Self::HitPoints(n) => u.unit.mHitPoints = n,
            Self::ResourceAmount(n) => u.unit.mResourceAmount = n,
            Self::TakeResource(n) => u.unit.mResourceAmount = u.unit.mResourceAmount.wrapping_sub(n),
            Self::CopyResourceType(_) => u.unit.mResourceType = source.0,
            Self::CopyResourceAmount(_) => u.unit.mResourceAmount = source.1,
            Self::ClearResourceType => u.unit.mResourceType = CU_VIEW_RESOURCE_NONE,
            Self::Class(_) => u.unit.mUnitClass = class,
            Self::ComplexSelf => u.unit.mComplexUnit = Some(id),
            Self::ClearComplex => u.unit.mComplexUnit = None,
            Self::ClearHidden => u.hidden_flags.store(0, std::sync::atomic::Ordering::Relaxed),
            Self::ClearStats => u.unit.mStats = None,
            Self::LastAttacker(_) => u.complex.mLastAttacker = attacker,
            Self::ClearDisabledReason => u.complex.mDisabledReason = 0,
            Self::ObjectKind(kind) => u.rts.mObjectKind.mValue = kind,
            Self::Invalidate => u.rts.mIsValid = false,
            Self::ClearTargetSearchTimer
            | Self::ClearFlightTime
            | Self::KeepCollisionCount
            | Self::ClearCollisionCount => {
                let Some(id) = u.unit.mComplexUnit else { return };
                let Some(cx) = w.units_mut().get_mut(id) else { return };
                match self {
                    Self::ClearTargetSearchTimer => cx.complex.mTargetSearchTimer = 0,
                    Self::ClearFlightTime => cx.complex.mFlightTime = 0,
                    Self::KeepCollisionCount => cx.complex.mF24C = cx.complex.mCollisionResolutionCount,
                    Self::ClearCollisionCount => cx.complex.mCollisionResolutionCount = 0.0,
                    _ => unreachable!(),
                }
            }
        }
    }
}

#[cfg(test)]
mod eu_world_tests {
    use super::*;
    use UnitEdit::*;

    #[test]
    fn complex_updates_follow_the_link_and_stop_after_clear() {
        let mut w = crate::World::new();
        let (id, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        ComplexSelf.apply_in(&mut w, unit);
        assert_eq!(w.units().get(id).unwrap().unit.mComplexUnit, Some(id));
        let cx = &mut w.units_mut().get_mut(id).unwrap().complex;
        cx.mTargetSearchTimer = 23;
        cx.mCollisionResolutionCount = 3.0;
        KeepCollisionCount.apply_in(&mut w, unit);
        ClearCollisionCount.apply_in(&mut w, unit);
        let cx = &w.units().get(id).unwrap().complex;
        assert_eq!((cx.mF24C, cx.mCollisionResolutionCount), (3.0, 0.0));
        assert_eq!(cx.mTargetSearchTimer, 23);
        ClearComplex.apply_in(&mut w, unit);
        ClearTargetSearchTimer.apply_in(&mut w, unit);
        assert_eq!(w.units().get(id).unwrap().unit.mComplexUnit, None);
        assert_eq!(w.units().get(id).unwrap().complex.mTargetSearchTimer, 23);
    }

    #[test]
    fn resource_copy_supports_self_missing_and_foreign_handles() {
        let mut w = crate::World::new();
        let (_, src) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
        let (_, dst) = w.units_mut().insert(Box::new(crate::world::Unit::new(false)), false);
        ResourceAmount(i32::MIN).apply_in(&mut w, src);
        TakeResource(1).apply_in(&mut w, src);
        CopyResourceAmount(src).apply_in(&mut w, dst);
        CopyResourceAmount(dst).apply_in(&mut w, dst);
        assert_eq!(rec::unit_in(&w, dst).unwrap().unit.mResourceAmount, i32::MAX);
        let mut other = crate::World::new();
        ResourceAmount(7).apply_in(&mut other, dst);
        assert_eq!(rec::unit_in(&w, dst).unwrap().unit.mResourceAmount, i32::MAX);
        CopyResourceAmount(0).apply_in(&mut w, dst);
        assert_eq!(rec::unit_in(&w, dst).unwrap().unit.mResourceAmount, 0);
    }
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
        EE_UNITS_AI_H_SET_COMMAND | EE_UNITS_AI_H_SET_NEXT_TRIGGER_TIME => {
            with_unit_mut(unit, |x| {
                if op == EE_UNITS_AI_H_SET_COMMAND {
                    x.complex.mCommand = crate::ids::ActionHandle::from_u64(a);
                } else {
                    x.complex.mNextTriggerTime = b as u32;
                }
            });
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
        EE_UNITS_CK_ROT_FRACTION
        | EE_UNITS_CK_HAS_ROTTING_TIME
        | EE_UNITS_CK_CURRENT_PLAYER
        | EE_UNITS_CK_ENEMY_OF_VIEWER
        | EE_UNITS_CK_OBSERVER => {
            return crate::world::game_hooks::with_world(|w| {
                if matches!(op, EE_UNITS_CK_ROT_FRACTION | EE_UNITS_CK_HAS_ROTTING_TIME) {
                    let Some(u) = rec::unit_in(w, a) else { return Some(0) };
                    let Some(cls) = u.unit.mUnitClass.and_then(|id| w.class(id)) else { return Some(0) };
                    let time = cls.fields.mRottingTime;
                    if op == EE_UNITS_CK_HAS_ROTTING_TIME {
                        return Some(i64::from(time != 0));
                    }
                    return Some(
                        u.unit
                            .mComplexUnit
                            .and_then(|id| w.units().get(id))
                            .map_or(0, |cx| bits(cx.complex.mRottingAwayTime as f32 / time as f32)),
                    );
                }
                let viewer = crate::world::WorldView::from_world(w)?.current_player()?.handle();
                Some(match op {
                    EE_UNITS_CK_CURRENT_PLAYER => viewer as i64,
                    EE_UNITS_CK_ENEMY_OF_VIEWER => Query::StanceToward(viewer).get(w, a),
                    _ => w
                        .player_id_of_addr(viewer as usize)
                        .and_then(|id| w.player(id))
                        .map_or(0, |p| i64::from(p.rts.mObserverMode)),
                })
            });
        }
        EE_UNITS_CK_IS_CLOAKABLE => with_unit(a, |u| i64::from(u.complex.mIsCloakable)).unwrap_or(0),
        EE_UNITS_CK_IS_CLOAKED => with_unit(a, |u| i64::from(u.complex.mIsCloaked)).unwrap_or(0),
        EE_UNITS_CK_OPACITY => with_unit(a, |u| bits(u.complex.mOpacity)).unwrap_or(0),
        EE_UNITS_CK_PLAYER => o.player() as i64,
        EE_UNITS_CK_CLOAKED => with_unit(a, |u| long(u.complex.mCloaked as i32)).unwrap_or(0),
        EE_UNITS_CK_CLEAR_CLOAKED | EE_UNITS_CK_KEEP_CLOAK | EE_UNITS_CK_SET_PLANET => {
            with_unit_mut(a, |u| match op {
                EE_UNITS_CK_CLEAR_CLOAKED => u.complex.mCloaked = 0,
                EE_UNITS_CK_KEEP_CLOAK => u.complex.mCloaked = c as u32,
                _ => u.complex.mPlanetID = c as u16,
            });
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
        EE_UNITS_US_PLAYER => player_handles(usize::try_from(b).ok().filter(|&i| i < 17)?).0 as i64,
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
    Some(match code {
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
    let read = match op {
        EE_UNITS_UAI_HAS_COMPUTER => Some((a, Query::HasComputer)),
        EE_UNITS_UAI_HAS_HUMAN => Some((a, Query::HasHuman)),
        EE_UNITS_UAI_DISABLED => Some((b, Query::ComplexDisabled)),
        EE_UNITS_UAI_PROTECTED => Some((b, Query::ComplexProtected)),
        EE_UNITS_UAI_SAME_PLAYER => Some((a, Query::SamePlayer(b))),
        EE_UNITS_UAI_STANCE => Some((a, Query::Stance(b))),
        _ => None,
    };
    if let Some((handle, query)) = read {
        return Some(crate::world::game_hooks::with_world(|w| query.get(w, handle)));
    }
    let u = U(a);
    let o = U(b);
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

/// `USavedID(p)`: a saved id held in a pointer member (its low 32 bits)
fn saved_id<T>(p: *mut T) -> i64 {
    i64::from(p as usize as u32)
}

/// The answer of `ee_units_dop_host`'s statement `op` (dop_repair.rs's, dop_load.rs's, dop_file.rs's and
/// dop_more.rs's statements on the complex unit or doppelganger `unit`) when it is a plain record read or store or one
/// Rust call (None: the game's host answers it).
#[allow(clippy::unnecessary_cast)] // c_long/c_ulong are 32-bit on Windows, 64-bit on LP64
pub(crate) fn dop_view(
    repair: &mut crate::units::dop_repair::RepairBuffers,
    op: i32,
    unit: u64,
    a: u64,
    b: i64,
    c: i64,
) -> Option<i64> {
    use crate::units::dop_file::*;
    use crate::units::dop_load::*;
    use crate::units::dop_more::*;
    use crate::units::dop_records::{CopyField, DopEdit, RecordEdit, UnitEdit};
    use crate::units::dop_repair::*;
    use crate::world::unit_class_fields::GraphicObjectHandle;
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
        EE_UNITS_DOP_SCRATCH_RESEARCH_CLEAR => {
            repair.research.clear();
            0
        }
        EE_UNITS_DOP_SCRATCH_RESEARCH_PUSH => {
            if let Some(entry) = with_unit(unit, |x| x.complex.mBuildQueue[b as usize]) {
                repair.research.push(entry);
            }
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
            u.set_link(resolved, |x| &mut x.mCitizenBuildQueue[b as usize])
        }
        EE_UNITS_DOP_HELD_RESOLVE => {
            let saved = pending_ref(unit, |r| r.held_units.get(b as usize).copied().unwrap_or(0));
            let resolved = crate::world::game_hooks::world_complex(saved);
            u.set_link(resolved, |x| &mut x.mHeldUnits[b as usize])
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
        EE_UNITS_DOP_CITIZEN_COUNT => with_unit(unit, |x| x.complex.mCitizenBuildQueue.len() as i64).unwrap_or(0),
        EE_UNITS_DOP_CITIZEN_REFERENCE => {
            let target = rec::with_units(|units| {
                units.get_by_handle(unit).map_or(0, |x| units.handle_of_opt(x.complex.mCitizenBuildQueue[b as usize]))
            });
            crate::units::cu_fwd_view::unit_reference(target);
            0
        }
        EE_UNITS_DOP_SCRATCH_CARGO_CLEAR => {
            repair.cargo.clear();
            0
        }
        EE_UNITS_DOP_SCRATCH_CARGO_PUSH => {
            repair.cargo.push(rec::unit_id(a));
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
        EE_UNITS_DOP_SET_PREVIOUS_PART => u.set_link(a, |x| &mut x.mPreviousPart),
        EE_UNITS_DOP_SET_NEXT_PART => u.set_link(a, |x| &mut x.mNextPart),
        EE_UNITS_DOP_SET_HOME_BASE => u.set_link(a, |x| &mut x.mHomeBase),
        EE_UNITS_DOP_SET_CONTAINER => u.set_link(a, |x| &mut x.mContainer),
        EE_UNITS_DOP_SET_GATHERED_FIELD => u.set_link(a, |x| &mut x.mGatheredResource),
        EE_UNITS_DOP_SET_LAST_RESOURCE_FIELD => u.set_link(a, |x| &mut x.mLastResource),
        EE_UNITS_DOP_SET_LAST_ATTACKER => u.set_link(a, |x| &mut x.mLastAttacker),
        EE_UNITS_DOP_SET_OWNER => u.set_link(a, |x| &mut x.mOwner),
        EE_UNITS_DOP_SET_MINE => u.set_link(a, |x| &mut x.mMine),
        EE_UNITS_DOP_SET_HOLDER => u.set_link(a, |x| &mut x.mHolder),
        EE_UNITS_DOP_HELD_COUNT => with_unit(unit, |x| x.complex.mHeldUnits.len() as i64).unwrap_or(0),
        EE_UNITS_DOP_SET_HELD => u.set_link(a, |x| &mut x.mHeldUnits[b as usize]),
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
        EE_UNITS_DOP_BUILD_QUEUE_COUNT => u.queue_len() as i64,
        EE_UNITS_DOP_BUILD_QUEUE_TECH => long(u.queue_entry(b as u64).mTechnology),
        EE_UNITS_DOP_NUM_TURRET_ANGLES => with_unit(unit, |x| long(x.complex.mNumTurretAngles)).unwrap_or(0),
        EE_UNITS_DOP_TURRET_ANGLE => with_unit(unit, |x| bits(x.complex.mTurretAngles[b as usize])).unwrap_or(0),
        EE_UNITS_DOP_HAS_TURRET_ANGLES => {
            with_unit(unit, |x| i64::from(!x.complex.mTurretAngles.is_empty())).unwrap_or(0)
        }
        // units round 22: RepairPointers' new angles (were the C++'s sRepairTurrets, new float[] and delete[])
        // units round 22 (were the C++ host's): a build goal's technology, the behaviours' table (ee_data's)
        EE_UNITS_DOP_BUILD_TECH => i64::from(crate::units::build::technology(a)),
        EE_UNITS_DOP_BEHAVIOR_GET => {
            ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, b as u32 as usize) as usize
                as i64
        }
        EE_UNITS_DOP_DEFAULT_BEHAVIOR => {
            ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, 5) as usize as i64
        }
        EE_UNITS_DOP_SCRATCH_TURRETS_NEW => {
            repair.turrets = vec![0.0; b as usize];
            0
        }
        EE_UNITS_DOP_SCRATCH_TURRET_SET => {
            repair.turrets[b as usize] = f32::from_bits(c as u32);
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
        EE_UNITS_DOP_NUM_AREA_EFFECTS => with_unit(unit, |x| ulong(x.complex.mNumAreaEffects)).unwrap_or(0),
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
        EE_UNITS_DOP_CATEGORY => rec::with_unit_class(unit, |_, cls| ulong(cls.fields.mCategory)).unwrap_or(0),
        EE_UNITS_DOP_RESOURCE_AMOUNT => with_unit(unit, |x| long(x.unit.mResourceAmount)).unwrap_or(0),
        EE_UNITS_DOP_SET_GATHERED_RESOURCE => body(EE_UNITS_CU_DO_SET_GATHERED_RESOURCE, unit, a as i64, 0, 0),
        EE_UNITS_DOP_SET_LAST_RESOURCE => body(EE_UNITS_CU_DO_SET_LAST_RESOURCE, unit, a as i64, 0, 0),
        EE_UNITS_DOP_LINK_USABLE => {
            with_unit(a, |x| i64::from(x.rts.mUnitID != 0 || x.unit.mResourceType != CU_VIEW_RESOURCE_NONE))
                .unwrap_or(0)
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
        EE_UNITS_DOPX_HAS_MODEL => i64::from(
            crate::units::obj_fields::with_doppelganger(unit, |d| !d.complex.mModel.is_null()).unwrap_or(false),
        ),
        EE_UNITS_DOPX_MODEL_SAVED_ID => {
            let ptr = crate::units::obj_fields::with_doppelganger(unit, |d| d.complex.mModel.as_ptr())
                .unwrap_or(std::ptr::null_mut());
            saved_id(ptr.cast::<std::ffi::c_void>())
        }
        _ => {
            let edit = match op {
                EE_UNITS_DOP_BUILD_QUEUE_CLEAR => RecordEdit::Unit(UnitEdit::ClearBuild),
                EE_UNITS_DOP_BUILD_QUEUE_ASSIGN => RecordEdit::Unit(UnitEdit::RestoreResearch(repair)),
                EE_UNITS_DOP_CITIZEN_QUEUE_CLEAR => RecordEdit::Unit(UnitEdit::ClearCitizens),
                EE_UNITS_DOP_IGNORED_TARGETS_CLEAR => RecordEdit::Unit(UnitEdit::ClearIgnored),
                EE_UNITS_DOP_CARGO_CLEAR => RecordEdit::Unit(UnitEdit::ClearCargo),
                EE_UNITS_DOP_CARGO_ASSIGN => RecordEdit::Unit(UnitEdit::RestoreCargo(repair)),
                EE_UNITS_DOP_SET_PATROL_GROUP => RecordEdit::Unit(UnitEdit::Patrol(PatrolGroupId::from_raw(a))),
                EE_UNITS_DOP_SET_CURRENT_RESEARCH => RecordEdit::Unit(UnitEdit::CurrentResearch(b as i32)),
                EE_UNITS_DOP_SET_BEHAVIOR => {
                    RecordEdit::Unit(UnitEdit::Behavior(crate::world::unit_fields::behavior_id_from_handle(a)))
                }
                EE_UNITS_DOP_SET_HERD => RecordEdit::Unit(UnitEdit::Herd(crate::ids::HerdHandle::from_u64(a))),
                EE_UNITS_DOP_HELD_ERASE => RecordEdit::Unit(UnitEdit::EraseHeld(b as usize)),
                EE_UNITS_DOP_BOUNDED_PATH_TILES_CLEAR => RecordEdit::Unit(UnitEdit::ClearTiles),
                EE_UNITS_DOP_BOUNDED_PATH_TILES_PUSH => {
                    RecordEdit::Unit(UnitEdit::PushTile(crate::world::unit_fields::EeUnitsTilePoint {
                        mX: b as i32,
                        mY: c as i32,
                    }))
                }
                EE_UNITS_DOP_SET_PHYSICS_ACTION => RecordEdit::Unit(UnitEdit::PhysicsAction(b as i32 as u32)),
                EE_UNITS_DOP_SET_PRODUCTION_TIME => RecordEdit::Unit(UnitEdit::ProductionTime(b as i32)),
                EE_UNITS_DOP_TURRETS_DELETE => RecordEdit::Unit(UnitEdit::ClearTurrets),
                EE_UNITS_DOP_TURRETS_ASSIGN => RecordEdit::Unit(UnitEdit::Turrets(std::mem::take(&mut repair.turrets))),
                EE_UNITS_DOP_SET_TURRET_ANGLE => {
                    RecordEdit::Unit(UnitEdit::TurretAngle(b as usize, f32::from_bits(c as u32)))
                }
                EE_UNITS_DOP_SET_WEAPON_TAG_POINT => RecordEdit::Unit(UnitEdit::WeaponTag(b as i32 as u32)),
                EE_UNITS_DOP_SET_NUM_AREA_EFFECTS => RecordEdit::Unit(UnitEdit::AreaEffects(b as u32)),
                EE_UNITS_DOP_SET_ROTTING_AWAY_TIME => RecordEdit::Unit(UnitEdit::RottingTime(b as i32)),
                EE_UNITS_DOP_SET_RESOURCE_AMOUNT => RecordEdit::Unit(UnitEdit::Resource(b as i32)),
                EE_UNITS_DOP_SET_ANIMATION_FRACTION => {
                    RecordEdit::Unit(UnitEdit::AnimationFraction(f32::from_bits(b as u32)))
                }
                EE_UNITS_DOP_SET_NEXT_FRAME => RecordEdit::Unit(UnitEdit::NextFrame(b as i32)),
                EE_UNITS_DOP_SET_COLLISION_RADIUS => {
                    RecordEdit::Unit(UnitEdit::CollisionRadius(f32::from_bits(b as u32)))
                }
                EE_UNITS_DOP_SET_PUSH_VELOCITY_X => RecordEdit::Unit(UnitEdit::PushX(f32::from_bits(b as u32))),
                EE_UNITS_DOP_SET_PUSH_VELOCITY_Y => RecordEdit::Unit(UnitEdit::PushY(f32::from_bits(b as u32))),
                EE_UNITS_DOP_SET_F24C => RecordEdit::Unit(UnitEdit::F24C(f32::from_bits(b as u32))),
                EE_UNITS_DOP_SET_AI_STATE => RecordEdit::Unit(UnitEdit::AIState(b as i32)),
                EE_UNITS_DOP_SET_NEXT_TRIGGER_TIME => RecordEdit::Unit(UnitEdit::TriggerTime(b as u32)),
                EE_UNITS_DOP_SET_FLIGHT_TIME => RecordEdit::Unit(UnitEdit::FlightTime(b as i32)),
                EE_UNITS_DOP_SET_LAST_HIT_POINTS => RecordEdit::Unit(UnitEdit::LastHitPoints(b as i32)),
                EE_UNITS_DOP_SET_GARRISON_COUNT => RecordEdit::Unit(UnitEdit::GarrisonCount(b as i32)),
                EE_UNITS_DOP_SET_POWER => RecordEdit::Unit(UnitEdit::Power(b as i32)),
                EE_UNITS_DOP_DELETABLE_FROM_CLASS => RecordEdit::ClassDeletability,
                EE_UNITS_DOPX_FINISH_FRACTIONS => RecordEdit::FinishFractions,
                EE_UNITS_DOP_TRANSFORMATION_OF => RecordEdit::Copy(CopyField::Transformation, a),
                EE_UNITS_DOP_COPY_TRANSFORMATION => RecordEdit::Copy(CopyField::DoppelgangerTransformation, a),
                EE_UNITS_DOP_FOUNDATION_OF => RecordEdit::Copy(CopyField::Foundation, a),
                EE_UNITS_DOP_PACK_RESOURCE => RecordEdit::Copy(CopyField::Resource, a),
                EE_UNITS_DOP_PACK_HIT_POINTS => RecordEdit::Copy(CopyField::HitPoints, a),
                EE_UNITS_DOP_FRAME_OF => RecordEdit::Copy(CopyField::Frame, a),
                EE_UNITS_DOP_ANIMATION_OF => RecordEdit::Copy(CopyField::Animation, a),
                EE_UNITS_DOP_SCALE_OF => RecordEdit::Copy(CopyField::Scale, a),
                EE_UNITS_DOP_SCALE_OF_CLASS => RecordEdit::Copy(CopyField::ClassScale, a),
                EE_UNITS_DOP_IDENTITY => {
                    RecordEdit::Doppelganger(DopEdit::Transformation(ee_base::math::types::GeTransformation::IDENTITY))
                }
                EE_UNITS_DOP_SET_POSITION => RecordEdit::Doppelganger(DopEdit::Position([
                    f32::from_bits(b as u32),
                    f32::from_bits(c as u32),
                    f32::from_bits(a as u32),
                ])),
                EE_UNITS_DOP_MARK_BUILT => RecordEdit::Doppelganger(DopEdit::MarkBuilt),
                EE_UNITS_DOP_FRAME_ZERO | EE_UNITS_DOPX_ZERO_FRAME => RecordEdit::Doppelganger(DopEdit::Frame(0)),
                EE_UNITS_DOP_ANIMATION_ZERO | EE_UNITS_DOPX_ZERO_ANIMATION => {
                    RecordEdit::Doppelganger(DopEdit::Animation(0))
                }
                EE_UNITS_DOP_NOT_FOUNDATION | EE_UNITS_DOPX_NOT_FOUNDATION => {
                    RecordEdit::Doppelganger(DopEdit::Foundation(false))
                }
                EE_UNITS_DOP_SET_TILE_X => RecordEdit::Doppelganger(DopEdit::TileX(b as i32)),
                EE_UNITS_DOP_SET_TILE_Y => RecordEdit::Doppelganger(DopEdit::TileY(b as i32)),
                EE_UNITS_DOPX_TILE_X_OFF => RecordEdit::Doppelganger(DopEdit::TileX(-10000)),
                EE_UNITS_DOPX_TILE_Y_OFF => RecordEdit::Doppelganger(DopEdit::TileY(-10000)),
                EE_UNITS_DOPX_ZERO_SCALE => RecordEdit::Doppelganger(DopEdit::Scale(0.0)),
                EE_UNITS_DOPX_CLEAR_MODEL => RecordEdit::Doppelganger(DopEdit::Model(GraphicObjectHandle::NONE)),
                EE_UNITS_DOPX_ZERO_HIT_POINTS => RecordEdit::Doppelganger(DopEdit::Packed(0)),
                EE_UNITS_DOPX_SET_MODEL => {
                    RecordEdit::Doppelganger(DopEdit::Model(GraphicObjectHandle::from_raw(a as usize)))
                }
                _ => return None,
            };
            crate::world::game_hooks::with_world_mut(|world| edit.apply(world, unit));
            0
        }
    };
    Some(v)
}

/// The answer of `EEUnitSaveOperation`'s statement `op` (EEComplexDoppelganger.cpp; dop_save.rs's and dop_load.rs's
/// statements on the complex unit `unit`) when it is a plain record read or store or one Rust call (None: the game's
/// callback answers it).
pub(crate) fn save_view(
    cursor: &mut crate::units::unit_save::LoadCursor,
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
    use crate::units::dop_records::{SaveQuery, UnitEdit};
    let edit = match op {
        EE_UNITS_DOPS_START_ACTION => {
            body(EE_UNITS_CU_DO_START_ACTION, unit, io.i as u32 as i32 as i64, 0, 0);
            return Some(0);
        }
        EE_UNITS_DOPS_CLEAR_LAST_ATTACKER => UnitEdit::ClearLastAttacker,
        EE_UNITS_DOPS_CLEAR_OWNER => UnitEdit::ClearOwner,
        EE_UNITS_UNIT_LOAD_SET => match index {
            EE_UNITS_UNIT_LOAD_SET_BUILD_QUEUE_SECOND => {
                cursor.build_flag = io.i as u32;
                return Some(0);
            }
            EE_UNITS_UNIT_LOAD_SET_SLOT => {
                cursor.slot = io.i as usize;
                return Some(0);
            }
            EE_UNITS_UNIT_LOAD_SET_CITIZEN_QUEUE_CLEAR => UnitEdit::ClearCitizens,
            EE_UNITS_UNIT_LOAD_SET_CITIZEN_QUEUE_PUSH => UnitEdit::PushCitizen(io.i as u32),
            EE_UNITS_UNIT_LOAD_SET_BUILD_QUEUE_CLEAR => UnitEdit::ClearBuild,
            EE_UNITS_UNIT_LOAD_SET_BUILD_QUEUE_PUSH => UnitEdit::PushBuild(cursor.entry(io.i as i32)),
            EE_UNITS_UNIT_LOAD_SET_HELD_RESIZE => UnitEdit::ResizeHeld(io.i as i32 as usize),
            EE_UNITS_UNIT_LOAD_SET_HELD_UNIT => UnitEdit::Held(cursor.slot, io.i as u32),
            EE_UNITS_UNIT_LOAD_SET_UNIT_VARIABLE => UnitEdit::Variable(cursor.slot, io.i as i32),
            EE_UNITS_UNIT_LOAD_SET_CARGO_CLEAR => UnitEdit::ClearCargo,
            EE_UNITS_UNIT_LOAD_SET_CARGO_PUSH => UnitEdit::PushCargo(io.i as u32),
            _ => return None,
        },
        _ => {
            let i = index as usize;
            let query = match op {
                EE_UNITS_DOPS_TURRET_ANGLE => SaveQuery::TurretAngle(i),
                EE_UNITS_DOPS_GOAL_QUEUE_COUNT => SaveQuery::GoalQueueCount,
                EE_UNITS_DOPS_HAS_HERD => SaveQuery::Herd,
                EE_UNITS_DOPS_CITIZEN_QUEUE_SIZE => SaveQuery::CitizenCount,
                EE_UNITS_DOPS_CITIZEN_VALID => SaveQuery::CitizenValid(i),
                EE_UNITS_DOPS_CITIZEN_ID => SaveQuery::CitizenId(i),
                EE_UNITS_DOPS_IGNORED_COUNT => SaveQuery::IgnoredCount,
                EE_UNITS_DOPS_IGNORED_TILE_X => SaveQuery::IgnoredTileX(i),
                EE_UNITS_DOPS_IGNORED_TILE_Y => SaveQuery::IgnoredTileY(i),
                EE_UNITS_DOPS_IGNORED_FROM_X => SaveQuery::IgnoredFromX(i),
                EE_UNITS_DOPS_IGNORED_FROM_Y => SaveQuery::IgnoredFromY(i),
                EE_UNITS_DOPS_IGNORED_UNIT_ID => SaveQuery::IgnoredUnitId(i),
                EE_UNITS_DOPS_IGNORED_TIME => SaveQuery::IgnoredTime(i),
                EE_UNITS_DOPS_HAS_CLASS => SaveQuery::HasClass,
                EE_UNITS_DOPS_CLASS_SCALE => SaveQuery::ClassScale,
                EE_UNITS_DOPS_HAS_LAST_ATTACKER => SaveQuery::LastAttacker,
                EE_UNITS_DOPS_HAS_OWNER => SaveQuery::Owner,
                EE_UNITS_UNIT_LOAD_GET if index == EE_UNITS_UNIT_LOAD_GET_TURRET_COUNT => SaveQuery::TurretCount,
                EE_UNITS_UNIT_LOAD_GET if index == EE_UNITS_UNIT_LOAD_GET_TURRET_ANGLE => {
                    SaveQuery::TurretAngle(io.i as usize)
                }
                _ => return None,
            };
            crate::world::game_hooks::with_world(|world| query.read(world, unit, io));
            return Some(0);
        }
    };
    rec::with_unit_mut(unit, |u| edit.apply(u));
    Some(0)
}
