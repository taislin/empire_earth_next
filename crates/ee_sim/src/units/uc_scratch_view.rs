//! The class host's scratch values, kept here (the units' lane, round 14): EEUnitClass.cpp's file statics that one
//! statement filled and the next read back (the three combat formulas' outputs, Heal's effect handle, the closest
//! tile, the turret part) are this thread's cells, and the statements that only stored or read them are answered
//! here before the C++ host is asked. A statement that still calls C++ is passed on to `ee_units_uc_host` with the
//! cell's address in an operand the original left unused; the ones whose callee is Rust call it from here.
//! [`uc_view`](super::uc_view::uc_view) asks [`scratch_view`] after the kinds' own statements.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::cell::{Cell, RefCell};

use crate::combat::captured::{ee_combat_heal_captured, ee_combat_regenerate_captured, ee_combat_timer_captured};
use crate::combat::{
    EeCombatHealIn, EeCombatHealOut, EeCombatRegenerateIn, EeCombatRegenerateOut, EeCombatTimerIn, EeCombatTimerOut,
};
use crate::units::rec::unit_view;
use crate::units::uc_anim::*;
use crate::units::uc_body::game::uc_host;
use crate::units::uc_body::*;
use crate::units::uc_class::*;
use crate::units::uc_create::*;
use crate::units::uc_media::{EE_UNITS_UC_CLASS_DEREFERENCE, EE_UNITS_UC_EFFECT_DEREFERENCE};
use crate::units::uc_produce::*;
use crate::units::uc_rest::{
    EE_UNITS_UC_R_CLASS_DEREFERENCE, EE_UNITS_UC_R_CLASS_REFERENCE, EE_UNITS_UC_R_ELEVATION_ATTACKER,
    EE_UNITS_UC_R_ELEVATION_LAUNCHER, EE_UNITS_UC_R_ELEVATION_TARGET, EE_UNITS_UC_R_SET_GONE_TIME,
    EE_UNITS_UC_R_VEC_TILES_CLEAR, EE_UNITS_UC_R_VEC_TILES_SIZE,
};
use crate::units::uc_view::Ctx;
use crate::units::ucb_gate::{
    EE_UNITS_UCB_GATE_TILES_CLEAR, EE_UNITS_UCB_MESH_Z, EE_UNITS_UCB_PLAYER_UNITS_OF_TYPE, EE_UNITS_UCB_RING,
    EE_UNITS_UCB_SORT_UNIQUE, EE_UNITS_UCB_TILES_LEVEL, EE_UNITS_UCB_TILES_SIZE, EE_UNITS_UCB_TILES_VEC,
    EE_UNITS_UCB_TILE_X, EE_UNITS_UCB_TILE_Y, EE_UNITS_UCB_UNITS_AT, EE_UNITS_UCB_UNITS_CLEAR,
    EE_UNITS_UCB_UNITS_OF_TYPE_ON_TILES, EE_UNITS_UCB_UNITS_ON, EE_UNITS_UCB_UNITS_SIZE, EE_UNITS_UCB_UNITS_VEC,
    EE_UNITS_UCB_WALL_GATE_TILES,
};
use crate::units::ucb_release::EE_UNITS_UCB_TILES_CLEAR;
use crate::units::ucg_sea::{EE_UNITS_UCG_GROUND_POINT, EE_UNITS_UCG_MESH_Z, EE_UNITS_UCG_TERRAIN_Z};
use crate::units::ucp_people::{EE_UNITS_UCP_GET_BUNDESWEHR, EE_UNITS_UCP_POWER_IS_PREREQUISITE};
use crate::units::ucs_impact::EE_UNITS_UCS_GROUND_POINT;
use crate::units::ucx_transports::EE_UNITS_UCX_UNLOAD_COST;
use crate::world::unit_fields::EeUnitsEffectHandle;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;

thread_local! {
    /// `EECombatTimer`'s, `EECombatHeal`'s and `EECombatRegenerate`'s last outputs (each read right after it)
    static TIMER: Cell<EeCombatTimerOut> = Cell::new(EeCombatTimerOut::default());
    static HEAL: Cell<EeCombatHealOut> = Cell::new(EeCombatHealOut::default());
    static REGENERATE: Cell<EeCombatRegenerateOut> = Cell::new(EeCombatRegenerateOut::default());
    /// Heal's effect handle (the effect manager fills it; 0 when it makes none)
    static HANDLE: Cell<EeUnitsEffectHandle> = const { Cell::new(EeUnitsEffectHandle { mValue: 0 }) };
    /// the closest tile's x and y (`GetClosestTile`'s and `EEUpdateUnitTile`'s outputs)
    static TILE: Cell<[i32; 2]> = const { Cell::new([0; 2]) };
    /// `FindTurretPart`'s part index
    static PART: Cell<u32> = const { Cell::new(0) };
    /// CreateUnitClasses' dbobjects file (an `FSFileSpec*`, `EEDbFindFile`'s output)
    static DB_FILE: Cell<usize> = const { Cell::new(0) };
    /// ProduceUnit's tile line (units round 22: was EEUnitClass.cpp's `sUcLine`)
    static LINE: RefCell<Vec<Tile>> = const { RefCell::new(Vec::new()) };
    /// the gate bodies' unit and tile lists, one per local of the originals (ucb_gate.rs; units round 22: were
    /// EEUnitClass.cpp's `sUcbUnits[9]` and `sUcbTiles[3]`); a handle is the list's address
    static UNIT_LISTS: [RefCell<Vec<u64>>; 9] = const { [const { RefCell::new(Vec::new()) }; 9] };
    static TILE_LISTS: RefCell<Vec<Vec<Tile>>> = const { RefCell::new(Vec::new()) };
}

type Tile = [i32; 2];

// the map's C++ reads (EEPhysics.cpp, EEFOFindNewTargetNearOldTarget.cpp)
use crate::units::uu_host::ee_units_uu_host_mesh_z;

/// Runs `f` on the gate body's unit list for 1-based slot handle `handle`.
pub(crate) fn with_unit_list<R>(handle: u64, f: impl FnOnce(&mut Vec<u64>) -> R) -> R {
    UNIT_LISTS.with(|l| f(&mut l[(handle - 1) as usize].borrow_mut()))
}

/// Runs `f` on the tile list for 1-based slot handle `handle` (1..=3 are the gate bodies' slots; >= 4 are
/// stack-scoped temporary lists pushed by `uu_host::with_tile_vec`).
pub(crate) fn with_tile_list<R>(handle: u64, f: impl FnOnce(&mut Vec<Tile>) -> R) -> R {
    TILE_LISTS.with(|l| {
        let mut lists = l.borrow_mut();
        if lists.len() < 3 {
            lists.resize_with(3, Vec::new);
        }
        f(&mut lists[(handle - 1) as usize])
    })
}

/// Pushes a fresh temporary tile list and returns its 1-based handle (>= 4).
pub(crate) fn push_tile_list() -> u64 {
    TILE_LISTS.with(|l| {
        let mut lists = l.borrow_mut();
        if lists.len() < 3 {
            lists.resize_with(3, Vec::new);
        }
        lists.push(Vec::new());
        lists.len() as u64
    })
}

/// Pops the temporary tile list pushed by [`push_tile_list`] and returns its contents.
pub(crate) fn pop_tile_list(handle: u64) -> Vec<Tile> {
    TILE_LISTS.with(|l| {
        let mut lists = l.borrow_mut();
        debug_assert_eq!(lists.len(), handle as usize);
        lists.pop().unwrap_or_default()
    })
}

fn ub_body(stmt: i32, objs: [u64; 2], args: [i64; 3]) -> i64 {
    crate::units::uu_body::game::call(stmt, objs, args)
}

/// `theUnit->GetModel()`: a complex foundation's is its player's foundation graphic (uu_body.rs), else its upgrade's
/// model.
fn unit_model(x: &Ctx<'_>) -> Option<u64> {
    let u = x.u()?;
    if u.is_complex() && u.complex_fields().mIsFoundation {
        let w = crate::units::uu_body::EE_UNITS_UB_DO_PLAYER_CLASS_GRAPHIC;
        let (player, class) = crate::world::game_hooks::with_world(|w| {
            let u = crate::units::rec::unit_in(w, x.unit)?;
            Some((
                crate::units::rec::player_handle_in(w, u.rts.mPlayer),
                u.unit.mUnitClass.and_then(|cid| w.class(cid)).map_or(0, crate::world::UnitClass::as_handle),
            ))
        })?;
        return Some(ub_body(w, [player, class], [0, 0, 0]) as u64);
    }
    Some(u.stats()?.links().mModel.raw() as u64)
}

/// `EEGetRules().Epoch(unit's player's mTechnologies->mCurrentEpoch)`: the rules' epoch (clamped; the defaults
/// without epochs, as ee_data's `ee_data_rules_epoch`).
fn unit_epoch_media(x: &Ctx<'_>) -> Option<ee_data::generated::rules_gen::EpochMedia> {
    let epoch = x.u()?.player()?.tech_tree()?.current_epoch();
    let epochs = &crate::tech::civ::rules().epochs;
    if epochs.is_empty() {
        return Some(Default::default());
    }
    let k = if epoch < 0 { 0 } else { epoch as usize };
    Some(epochs[k.min(epochs.len() - 1)].clone())
}

/// The Bundeswehr power's record, if any.
fn bundeswehr() -> Option<crate::tech::civ::EeTechCivPower> {
    let id = crate::tech_consts::EECivPowerID::kCivPowerBundeswehr as i32;
    crate::tech::civ::with_tables(|t| t.power(id).copied())
}

/// The gate bodies' unit list `which` (its 1-based slot handle).
pub(crate) fn gate_units(which: usize) -> u64 {
    (which + 1) as u64
}

#[inline]
fn ptr_mut<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn host(x: &Ctx<'_>, op: i32, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
    uc_host(op, [x.class, x.unit, a], [b, c], f)
}

/// `(int32_t)` of a `long` member, as the formulas' inputs took them.
fn i(v: i32) -> i32 {
    v as i32
}

/// Executes a typed [`UcTypedOp`] directly against owned Rust state (zero raw pointer derefs).
pub(crate) fn run_typed(op: UcTypedOp<'_>) -> i64 {
    match op {
        UcTypedOp::ClassFill { class, record, input } => {
            if let Some(bytes) = ee_data::tables::object_bytes_by_addr(record as usize) {
                let filled = crate::units::unit_class_fields::fill_from_bytes(&bytes, input);
                crate::world::game_hooks::with_world_mut(|w| {
                    if let Some(uc) = w.unit_classes_mut().by_handle_mut(class) {
                        uc.fields = filled;
                    }
                });
            }
            0
        }
        UcTypedOp::LocationMatrix { target, out, .. } => {
            if let Some(m) = crate::units::rec::with_unit(target, |u| u.physical_model.location.m) {
                *out = m;
            }
            0
        }
        UcTypedOp::AlignYaw { target, placement, adjusted, .. } => {
            let Some(m) = crate::units::rec::with_unit(target, |u| u.physical_model.location.m) else {
                return 0;
            };
            let mut adj = GeTransformation { m };
            let yaw = GeTransformation { m: *placement }.orientation().yaw;
            adj.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
            *adjusted = adj.m;
            crate::units::u12a_small::game::set_transformation_of(target, adjusted, true);
            0
        }
        UcTypedOp::BaseCreateAt { class, m, player_flag, creator, .. } => crate::units::uc_create::game::call(
            EE_UNITS_UC_DO_BASE_CREATE_UNIT_AT,
            [class, 0, creator],
            [(player_flag >> 1) as i32 as i64, player_flag & 1],
            None,
            Some(m),
        ),
        UcTypedOp::CreateUnitAt { op, unit, target_class, m, player, .. } => {
            use crate::units::uck_dispatch::game::create_unit_at;
            match op {
                EE_UNITS_UC_CREATE_AT => {
                    let Some(pid) = crate::world::game_hooks::with_world(|w| {
                        let u = crate::units::rec::unit_in(w, unit)?;
                        let ph = crate::units::rec::player_handle_in(w, u.rts.mPlayer);
                        Some(w.player_by_handle(ph)?.rts.mPlayerID as i64)
                    }) else {
                        return 0;
                    };
                    create_unit_at(target_class, unit, Some(m), pid, 0)
                }
                EE_UNITS_UC_CREATE_AT_FOR => create_unit_at(target_class, 0, Some(m), player as i32 as i64, 0),
                EE_UNITS_UC_CREATE_AT_BY => create_unit_at(target_class, unit, Some(m), player as i32 as i64, 0),
                crate::units::ucg_ground::EE_UNITS_UCG_CREATE_PLANE => {
                    crate::units::uc_fwd_view::complex_of(create_unit_at(target_class, unit, Some(m), 0, 0))
                }
                crate::units::uca_air::EE_UNITS_UCA_CREATE_CARRIED => crate::units::uc_fwd_view::complex_of(
                    create_unit_at(target_class, unit, Some(m), player as i32 as i64, 0),
                ),
                _ => 0,
            }
        }
        UcTypedOp::TurnGatePart { m, direction, index, .. } => {
            let mut t = GeTransformation { m: *m };
            let r = crate::units::ucn_noted::turn_gate_part(&mut t, direction as i32, index as i32) as i64;
            *m = t.m;
            r
        }
        UcTypedOp::UnloadById { unit, m, cargo_id, .. } => {
            crate::units::cu_body::game::unload_cargo_by_id_matrix(unit, cargo_id as u32 as i64, m) as i64
        }
    }
}

/// The statement `op` when it is one of the scratch values'.
pub(crate) fn scratch_view(x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let interval = || crate::tech::civ::rules().combat.regeneration_interval;
    Some(match op {
        // CreateUnitClasses' dbobjects file: found into the cell (its address in a), tested, loaded and deleted (its value
        // in a)
        EE_UNITS_UC_DB_FIND => host(x, op, DB_FILE.with(|d| d.as_ptr() as usize as u64), b, c, f),
        EE_UNITS_UC_DB_FILE => i64::from(DB_FILE.get() != 0),
        EE_UNITS_UC_DB_LOAD | EE_UNITS_UC_DB_DELETE => host(x, op, DB_FILE.get() as u64, b, c, f),
        // `gPhysics->GetRandom()`
        EE_UNITS_UC_RANDOM => {
            f[0] = crate::units::uc_view::physics_generate();
            0
        }
        // HealGarrison's timer: EECombatTimer({mRegenerationTimer, gPhysics->mTickTimeMs, the rules' interval})
        EE_UNITS_UC_COMBAT_TIMER => {
            let u = x.u()?;
            let input = EeCombatTimerIn {
                timer: i(u.complex_fields().mRegenerationTimer),
                tick_ms: x.world()?.tick_ms() as i32 as i32,
                interval: interval(),
            };
            let out = ee_combat_timer_captured(&input);
            TIMER.set(out);
            i64::from(out.due)
        }
        EE_UNITS_UC_TIMER_VALUE => i64::from(TIMER.get().timer),
        // a garrisoned unit a's heal: EECombatHeal({a->GetHitPoints(), mStats->mHealingPoints, a's max hit points})
        EE_UNITS_UC_COMBAT_HEAL => {
            let (u, o) = (x.u()?, x.o()?);
            let input = EeCombatHealIn {
                hit_points: o.hit_points() as i32,
                healing: i(u.stats()?.upgrade().fields.mHealingPoints),
                max_hit_points: o.stats()?.max_hit_points() as i32,
            };
            let out = ee_combat_heal_captured(&input);
            HEAL.set(out);
            i64::from(out.set)
        }
        EE_UNITS_UC_HEAL_HIT_POINTS => i64::from(HEAL.get().hit_points),
        // Regenerate's: EECombatRegenerate({mRegenerationTimer, the tick, mHitPoints, the stats' regeneration and
        // maximum, the rules' interval})
        EE_UNITS_UC_COMBAT_REGENERATE => {
            let u = x.u()?;
            let stats = u.stats()?;
            let input = EeCombatRegenerateIn {
                timer: i(u.complex_fields().mRegenerationTimer),
                tick_ms: x.world()?.tick_ms() as i32 as i32,
                hit_points: u.hit_points() as i32,
                regeneration: i(stats.upgrade().fields.mRegeneration),
                max_hit_points: stats.max_hit_points() as i32,
                interval: interval(),
            };
            let out = ee_combat_regenerate_captured(&input);
            REGENERATE.set(out);
            i64::from(out.set)
        }
        EE_UNITS_UC_REGENERATE_HIT_POINTS => i64::from(REGENERATE.get().hit_points),
        EE_UNITS_UC_REGENERATE_TIMER => i64::from(REGENERATE.get().timer),
        // Heal's handle: reset, filled by the effect's creation (its address in c), read
        EE_UNITS_UC_RESET_HANDLE => {
            HANDLE.set(EeUnitsEffectHandle { mValue: 0 });
            0
        }
        EE_UNITS_UC_HEAL_BETWEEN | EE_UNITS_UC_HEAL_ON_TARGET => {
            use crate::world::effects::{effects, EffectPlace, EffectRequest};
            let target = crate::combat::goal_heal::ee_combat_heal_target(b as u64);
            let place = if op == EE_UNITS_UC_HEAL_BETWEEN {
                EffectPlace::BetweenUnits { from: x.unit, to: target }
            } else {
                EffectPlace::Unit { unit: target, keeps_unit: false, tag_point: 0, goal_index: 0 }
            };
            let created = effects().create(&EffectRequest { graphic_effect: x.a, place });
            if !created.handle.is_none() {
                HANDLE.set(EeUnitsEffectHandle { mValue: created.handle.0 });
            }
            i64::from(created.result != 0)
        }
        EE_UNITS_UC_HANDLE => i64::from(HANDLE.get().mValue),
        // the closest tile of the point f (from b, c) into the cell (its address in a), then its x and y
        EE_UNITS_UC_CLOSEST_TILE => {
            TILE.set([b as i32, c as i32]);
            host(x, op, TILE.with(|t| t.as_ptr() as usize as u64), b, c, f)
        }
        EE_UNITS_UC_TILE_OUT_X => TILE.get()[0] as i64,
        EE_UNITS_UC_TILE_OUT_Y => TILE.get()[1] as i64,
        // `EEUpdateUnitTile(a, theUnit, &x, &y)` (its body is Rust: uu_body.rs)
        EE_UNITS_UC_UPDATE_UNIT_TILE => {
            let tile = TILE.with(|t| t.as_ptr() as usize);
            let y = tile + std::mem::size_of::<i32>();
            ub_body(crate::units::uu_body::EE_UNITS_UB_DO_UPDATE_UNIT_TILE, [x.a, x.unit], [tile as i64, y as i64, 0]);
            0
        }
        // the turret part into the cell (its address in a), then the part
        EE_UNITS_UC_FIND_TURRET_PART => host(x, op, PART.with(|p| p.as_ptr() as usize as u64), b, c, f),
        EE_UNITS_UC_TURRET_PART => PART.get() as i64,
        // `theOther->CanGather(b, b->GetTileX(), b->GetTileY(), false, true)` (its body is Rust: eu_body.rs)
        EE_UNITS_UC_CAN_GATHER => {
            let (tx, ty) = unit_view(x.t, b as u64)?.tile_xy();
            // SAFETY: the member's call
            i64::from(
                { crate::units::eu_body::game::ee_units_eu_can_gather(ptr_mut(x.a), ptr_mut(b as u64), tx, ty, 0, 1) }
                    != 0,
            )
        }
        // effect a's `Covers(owner's player id, unit b, the owner's location's x and y)` (its owner `mUnit` from the
        // C++ host; `EEAreaEffect::Covers` is ee_game's, out of ee_sim's reach)
        EE_UNITS_UC_EFFECT_COVERS => {
            let owner = host(x, EE_UNITS_UC_EFFECT_OWNER, x.a, 0, 0, &mut [0.0; 4]) as u64;
            let o = unit_view(x.t, owner)?;
            let (player, at) = (u64::from(o.player()?.id()), o.location());
            // the C++ statement with the owner's player id in c and its x and y in f
            f[0] = at[0];
            f[1] = at[1];
            host(x, op, x.a, b, player as i64, f)
        }
        // Class refcounts are retired (classes live in World's UnitClassTable until ReleaseUnitClasses).
        EE_UNITS_UC_R_CLASS_REFERENCE | EE_UNITS_UC_R_CLASS_DEREFERENCE | EE_UNITS_UC_CLASS_DEREFERENCE => 0,
        // Units use safe arena-checked refcounting; graphic effects still use raw refcounting.
        EE_UNITS_UC_REFERENCE => {
            crate::units::cu_fwd_view::unit_reference(x.a);
            0
        }
        EE_UNITS_UC_DEREFERENCE => {
            crate::units::cu_fwd_view::unit_dereference(x.a);
            0
        }
        EE_UNITS_UC_EFFECT_REFERENCE | EE_UNITS_UC_EFFECT_DEREFERENCE => {
            // SAFETY: live counted graphic effect handle
            unsafe {
                if op == EE_UNITS_UC_EFFECT_REFERENCE {
                    ee_base::util::refcount::reference(ptr_mut(x.a));
                } else {
                    ee_base::util::refcount::release(ptr_mut(x.a));
                }
            }
            0
        }
        // the world's map: the ground point of f, the mesh's height at f's x and y or at the vertex (b, c) (CreateUnit's
        // map, which may be one being made, stays the C++ host's)
        EE_UNITS_UCG_GROUND_POINT | EE_UNITS_UCS_GROUND_POINT => {
            let out = (crate::host::game().ee_units_pm_host_ground_point)(f[0], f[1], f[2]);
            f[..3].copy_from_slice(&out);
            0
        }
        EE_UNITS_UCG_MESH_Z | EE_UNITS_UCB_MESH_Z => {
            f[0] = (crate::host::game().ee_units_pm_host_mesh)(1, f[0], f[1]);
            0
        }
        EE_UNITS_UCG_TERRAIN_Z => {
            let map = x.world()?.map()?.handle();
            f[0] = ee_units_uu_host_mesh_z(map, b as i32, c as i32);
            0
        }
        EE_UNITS_UCX_UNLOAD_COST => i64::from(crate::units::ucx_transports::FORTRESS_UNLOAD_COST),
        // `gWorld.mTimeOfDay`
        EE_UNITS_UC_TIME_OF_DAY => {
            f[0] = x.world()?.fields().get().mTimeOfDay;
            0
        }
        // `EEGetRules().mCombat.IsElevationLauncher(b)` (Attacker, Target)
        EE_UNITS_UC_R_ELEVATION_LAUNCHER | EE_UNITS_UC_R_ELEVATION_ATTACKER | EE_UNITS_UC_R_ELEVATION_TARGET => {
            let combat = &crate::tech::civ::rules().combat;
            let list = match op {
                EE_UNITS_UC_R_ELEVATION_LAUNCHER => &combat.elevation_launchers,
                EE_UNITS_UC_R_ELEVATION_ATTACKER => &combat.elevation_attackers,
                _ => &combat.elevation_targets,
            };
            i64::from(list.contains(&(b as i32 as i32)))
        }
        // `class->mLastUnitGoneTime = TMGetTime()`
        EE_UNITS_UC_R_SET_GONE_TIME => {
            crate::units::uc_view::with_class_mut(&x.cls()?, |c| {
                c.mLastUnitGoneTime = ee_base::time::ee_time_get() as i32;
            });
            0
        }
        // unit a's first goal queue's new goal b (goals.rs)
        EE_UNITS_UC_QUEUE_GOAL_ON => {
            crate::units::goals::ee_units_unit_queue_goal(x.a, b as u64, 0);
            0
        }
        // `ee_units_group_contains(theUnit->GetPlayer()->mActiveGroup, theUnit)` (group_obj.rs)
        EE_UNITS_UC_GROUP_CONTAINS | EE_UNITS_UC_PLAYER_GROUP_CONTAINS => {
            let group = x.u()?.player()?.active_group_handle();
            i64::from(crate::units::group_obj::contains(ptr_mut(group), x.unit))
        }
        // a gate's first part's `GetCommandType()` (uc_rest.rs)
        crate::units::uck_dispatch::EE_UNITS_UCK_D_FIRST_PART_COMMAND => {
            let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_FIRST_PART;
            let first = crate::units::uc_rest::game::call(w, (0, 0), (x.unit, 0, 0));
            i64::from(unit_view(x.t, first as u64)?.command_type())
        }
        // `EECanHeal(theUnit, theOther)` (uu_fill.rs)
        crate::units::uc_rest::EE_UNITS_UC_R_CAN_HEAL => {
            i64::from(crate::units::uu_fill::game::ee_units_lf_can_heal(x.unit, x.a) != 0)
        }
        // the registered unit types (uc_rest.rs): `sUnitTypes.push_back(b)`; sorted by their classes' names (the
        // language strings of `mNameStringID`, missing ones empty)
        crate::units::uc_rest::EE_UNITS_UC_R_TYPES_PUSH => {
            crate::units::uc_rest::unit_types_push(b as u32 as u32);
            0
        }
        EE_UNITS_UC_SORT_TYPES => {
            crate::units::uc_rest::unit_types_sort_by_resource_name();
            0
        }
        // the unit's model's animation state b (its record's arrays: `GetModel()->mLoops[b]` ..)
        EE_UNITS_UC_MODEL_LOOPS
        | EE_UNITS_UC_MODEL_SPEED_SCALED
        | EE_UNITS_UC_MODEL_SHARES_FRAMES
        | EE_UNITS_UC_MODEL_HOLD_TIME
        | EE_UNITS_UC_MODEL_START_FRAME
        | EE_UNITS_UC_MODEL_LAST_FRAME
        | EE_UNITS_UC_MODEL_FRAME_COUNT
        | EE_UNITS_UC_MODEL_FRAME_TIME
        | EE_UNITS_UC_MODEL_SOUND1_FRAME
        | EE_UNITS_UC_MODEL_SOUND2_FRAME => {
            let i = b as usize;
            crate::units::rec::with_graphic_fields(unit_model(x)?, |g| match op {
                EE_UNITS_UC_MODEL_LOOPS => i64::from(g.mLoops[i]),
                EE_UNITS_UC_MODEL_SPEED_SCALED => i64::from(g.mIsSpeedScaled[i]),
                EE_UNITS_UC_MODEL_SHARES_FRAMES => i64::from(g.mSharesFrames[i]),
                EE_UNITS_UC_MODEL_HOLD_TIME => g.mHoldTimes[i] as u64 as i64,
                EE_UNITS_UC_MODEL_START_FRAME => g.mStartFrames[i] as u64 as i64,
                EE_UNITS_UC_MODEL_LAST_FRAME => g.mLastFrames[i] as u64 as i64,
                EE_UNITS_UC_MODEL_FRAME_COUNT => g.mFrameCounts[i] as u64 as i64,
                EE_UNITS_UC_MODEL_FRAME_TIME => g.mFrameTimes[i] as u64 as i64,
                EE_UNITS_UC_MODEL_SOUND1_FRAME => g.mSound1Frames[i] as u64 as i64,
                _ => g.mSound2Frames[i] as u64 as i64,
            })?
        }
        // effect a's `static_cast<unsigned long>(mKind)` (its record); sound a's `mSampleID`
        EE_UNITS_UC_EFFECT_KIND => crate::units::uc_view::effect_fields(x.a).mKind as u32 as u64 as i64,
        EE_UNITS_UC_SAMPLE_ID => crate::world::game_hooks::sound_sample_id(x.a) as u64 as i64,
        // tile a's `GetHeight()`
        crate::units::uca_air::EE_UNITS_UCA_TILE_HEIGHT_OF => {
            f[0] = x.ot()?.height();
            0
        }
        // `gUIManager->mInScenarioEditor && !gWorld.mGameScreenActive`
        crate::units::ucb_gate::EE_UNITS_UCB_IN_EDITOR => {
            i64::from((crate::host::game().ee_screens_ui_in_scenario_editor)() && !x.world()?.game_screen_active())
        }
        // the unit utilities' bodies (uu_body.rs) the C++ statements called: EEMovePassengers(a, unit, false),
        // EEGetHelicopterPriestDestination(unit, f), EEFindTargetNear(unit, b, c, f0), EEConvertUnit(a, the unit's
        // player id, true) / EEConvertUnit(unit, 0, false)
        EE_UNITS_UC_MOVE_PASSENGERS
        | crate::units::uc_rest::EE_UNITS_UC_R_PRIEST_DESTINATION
        | crate::units::uca_air::EE_UNITS_UCA_FIND_TARGET_NEAR
        | crate::units::ucp_people::EE_UNITS_UCP_CONVERT_UNIT
        | crate::units::uca_air::EE_UNITS_UCA_CONVERT => {
            use crate::units::uu_body::*;
            let (what, a, bb, cc, dd, ee) = match op {
                EE_UNITS_UC_MOVE_PASSENGERS => (EE_UNITS_UB_DO_MOVE_PASSENGERS, x.a, x.unit, 0, 0, 0),
                crate::units::uc_rest::EE_UNITS_UC_R_PRIEST_DESTINATION => {
                    (EE_UNITS_UB_DO_HELICOPTER_PRIEST_DESTINATION, x.unit, f.as_mut_ptr() as usize as u64, 0, 0, 0)
                }
                crate::units::uca_air::EE_UNITS_UCA_FIND_TARGET_NEAR => (
                    EE_UNITS_UB_DO_FIND_TARGET_NEAR,
                    x.unit,
                    0,
                    b as i32 as i64,
                    c as i32 as i64,
                    i64::from(f[0].to_bits()),
                ),
                crate::units::ucp_people::EE_UNITS_UCP_CONVERT_UNIT => {
                    (EE_UNITS_UB_DO_CONVERT_UNIT, x.a, 0, i64::from(x.u()?.player()?.id()), 1, 0)
                }
                _ => (EE_UNITS_UB_DO_CONVERT_UNIT, x.unit, 0, 0, 0, 0),
            };
            ub_body(what, [a, bb], [cc, dd, ee])
        }
        // `theUnit->GetCargo(b)` (its Rust array)
        EE_UNITS_UC_CARGO_AT => x.u()?.cargo_handle(b as usize) as i64,
        // the unit's epoch's removal media (the rules): the effects' count, the pitch offset, the thunder interval
        crate::units::ucp_people::EE_UNITS_UCP_REMOVAL_EFFECT_COUNT => {
            unit_epoch_media(x)?.removal_effects.len() as i64
        }
        crate::units::ucp_people::EE_UNITS_UCP_REMOVAL_PITCH_OFFSET => {
            f[0] = unit_epoch_media(x)?.removal_pitch_offset;
            0
        }
        crate::units::ucp_people::EE_UNITS_UCP_THUNDER_EVERY => i64::from(unit_epoch_media(x)?.removal_thunder_every),
        // ProduceUnit's tile line: from unit a's tile to (b, c), both ends, thin (EEGetTileLine; uu_line.rs)
        EE_UNITS_UC_LINE_RESET => {
            LINE.with(|l| l.borrow_mut().clear());
            0
        }
        EE_UNITS_UC_TILE_LINE => {
            let (tx, ty) = x.o()?.tile_xy();
            let mut h = crate::units::uu_line::game_host();
            let line =
                crate::units::uu_line::tile_line_recorded(&mut h, tx as i32, ty as i32, b as i32, c as i32, true, true);
            LINE.with(|l| *l.borrow_mut() = line.iter().map(|&(x, y)| [x, y]).collect());
            0
        }
        EE_UNITS_UC_LINE_LEN => LINE.with(|l| l.borrow().len() as i64),
        EE_UNITS_UC_LINE_X => LINE.with(|l| l.borrow().get(b as usize).map_or(0, |t| i64::from(t[0]))),
        EE_UNITS_UC_LINE_Y => LINE.with(|l| l.borrow().get(b as usize).map_or(0, |t| i64::from(t[1]))),
        // the gate bodies' lists (ucb_gate.rs): Rust's, a handle is the 1-based slot index
        EE_UNITS_UCB_UNITS_VEC => gate_units(b as usize) as i64,
        EE_UNITS_UCB_TILES_VEC => (b as usize + 1) as i64,
        EE_UNITS_UCB_UNITS_SIZE => with_unit_list(x.a, |v| v.len() as i64),
        EE_UNITS_UCB_UNITS_AT => with_unit_list(x.a, |v| v[b as usize] as i64),
        EE_UNITS_UCB_UNITS_CLEAR => {
            with_unit_list(x.a, |v| v.clear());
            0
        }
        EE_UNITS_UCB_GATE_TILES_CLEAR => {
            with_tile_list(x.a, |v| v.clear());
            0
        }
        EE_UNITS_UCB_TILES_SIZE => with_tile_list(x.a, |v| v.len() as i64),
        EE_UNITS_UCB_TILE_X => i64::from(with_tile_list(x.a, |v| v[b as usize][0])),
        EE_UNITS_UCB_TILE_Y => i64::from(with_tile_list(x.a, |v| v[b as usize][1])),
        EE_UNITS_UCB_WALL_GATE_TILES => {
            with_tile_list(x.a, |v| {
                crate::units::ucn_noted::wall_gate_tiles_into(b as i32, (b >> 32) as i32, c as i32, v);
            });
            0
        }
        EE_UNITS_UCB_UNITS_ON => {
            let tiles = with_tile_list(x.a, |v| v.clone());
            with_unit_list(b as u64, |out| crate::units::uu_ffi::units_on(&tiles, out));
            0
        }
        EE_UNITS_UCB_UNITS_OF_TYPE_ON_TILES => {
            let tiles = with_tile_list(x.a, |v| v.clone());
            with_unit_list(c as u64, |out| crate::units::uu_ffi::units_of_type_on_tiles(&tiles, b as i32, out));
            0
        }
        EE_UNITS_UCB_PLAYER_UNITS_OF_TYPE => {
            with_unit_list(x.a, |out| crate::units::uu_ffi::player_units_of_type(b as i32, c as i32, out));
            0
        }
        EE_UNITS_UCB_RING => {
            let ring = crate::units::uu_ffi::square_ring_tiles(b as i32, (b >> 32) as i32, c as i32);
            with_tile_list(x.a, |v| *v = ring);
            0
        }
        EE_UNITS_UCB_TILES_LEVEL => i64::from(with_tile_list(x.a, |v| crate::units::ucn_noted::tiles_level(v))),
        // a C++ tile vector's (a building's surrounding tiles): `clear()`, `size()`, and EESortUnique's sort (MSVC's
        // `std::sort` with U2DPoint's `<`: the lower y, then the larger x) and `unique`
        EE_UNITS_UCB_TILES_CLEAR
        | EE_UNITS_UC_R_VEC_TILES_CLEAR
        | EE_UNITS_UC_R_VEC_TILES_SIZE
        | EE_UNITS_UCB_SORT_UNIQUE => match op {
            EE_UNITS_UCB_TILES_CLEAR | EE_UNITS_UC_R_VEC_TILES_CLEAR => {
                crate::units::uu_host::set_tiles_handle(x.a, &[]);
                0
            }
            EE_UNITS_UC_R_VEC_TILES_SIZE => crate::units::uu_host::tiles_of_handle(x.a).len() as i64,
            _ => {
                let mut tiles = crate::units::uu_host::tiles_of_handle(x.a);
                crate::units::msvc_sort::sort_by(&mut tiles, |p, q| p[1] < q[1] || (p[1] == q[1] && p[0] > q[0]));
                tiles.dedup();
                crate::units::uu_host::set_tiles_handle(x.a, &tiles);
                0
            }
        },
        // ResearchTechnology's Bundeswehr test (`GetPower(kCivPowerBundeswehr, ...)`, then the power's technology is
        // node a's first prerequisite)
        EE_UNITS_UCP_GET_BUNDESWEHR => i64::from(bundeswehr().is_some()),
        EE_UNITS_UCP_POWER_IS_PREREQUISITE => i64::from(
            bundeswehr().unwrap_or_default().mTechnology as i32 == crate::units::tech_cases::node_prerequisite1(x.a),
        ),
        _ => return None,
    })
}
