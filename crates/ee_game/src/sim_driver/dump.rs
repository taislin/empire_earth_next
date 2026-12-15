//! TEST ONLY: the driver's reads of the whole state (was EESim.cpp's): the per-CT checksum line's fields
//! (--checksum-trace) and the state dump (--dump-at, --dump-load, --dump-tick), item by item, so two dumps name the
//! units and players that differ. Reads only; every C++ member or call is one host case ([`super::sim_ops`], the
//! `Dm*` operations of EESim.cpp's `ee_simcpp_sim` and `ee_simcpp_sim_float`). The C runtime's `%a`, `%lu` (a 32-bit
//! `unsigned long`), `%ld` and `%08lx` are written as the C++ wrote them ([`hexf`], [`lu`], [`ld`], [`x8`]).

use super::sim_ops::{h, hdd, EeSimDriverSim as O};
use crate::gamecpp as gc;
use ee_sim::world::player_fields::EeUnitsPlayerSaved;

/// The out-of-synch checksum's parts read for the per-CT line: unit hit points and tiles (1), positions, heights,
/// commands and update counts (2), calamities (0x10), air traffic (0x40), the continent manager's checksum (0x100).
/// Left out because reading them is not free of effects: 4, the map's window checksum, advances the map's checksum
/// cursor (EEMap::ComputeChecksum); and 0x20, the goals, copies each goal queue and dereferences goal members the
/// multiplayer game (flag 1 only) never reads. The game's own OOS check uses flag 1.
const CHECKSUM_FLAGS: u32 = 0x1 | 0x2 | 0x10 | 0x40 | 0x100;

/// `%lu` of a 32-bit `unsigned long`.
fn lu(v: i64) -> u32 {
    v as u32
}

/// `%ld` of a 32-bit `long`.
fn ld(v: i64) -> i32 {
    v as i32
}

/// `%08lx` of a 32-bit value.
fn x8(v: i64) -> String {
    format!("{:08x}", v as u32)
}

/// The C runtime's (UCRT's) `%a` of a double: `[-]0x1.<13 hex digits>p<+|-><exponent>`, subnormals
/// `0x0.<13>p-1022`, zero `0x0.0000000000000p+0`; `inf`, `nan`, `-nan(ind)` (the default quiet NaN).
pub fn hexf(v: f64) -> String {
    let bits = v.to_bits();
    let sign = if bits >> 63 != 0 { "-" } else { "" };
    let exp = ((bits >> 52) & 0x7ff) as i64;
    let man = bits & 0x000f_ffff_ffff_ffff;
    if exp == 0x7ff {
        if man == 0 {
            return format!("{sign}inf");
        }
        if sign == "-" && man == 0x0008_0000_0000_0000 {
            return "-nan(ind)".to_string();
        }
        return format!("{sign}nan");
    }
    if exp == 0 {
        if man == 0 {
            return format!("{sign}0x0.0000000000000p+0");
        }
        return format!("{sign}0x0.{man:013x}p-1022");
    }
    let e = exp - 1023;
    let es = if e < 0 { "-" } else { "+" };
    format!("{sign}0x1.{man:013x}p{es}{}", e.abs())
}

pub(super) struct Checksum {
    owner: &'static crate::sim_world::WorldCell,
    pub text: String,
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
}

/// --checksum-trace's fields (the driver writes "CT <n> " or "LOADED " before them; the physics thread, under the
/// world's write lock, after the CT's last physics tick). Only reads: no random draws, no caches filled;
/// EEPhysics::mLastOutOfSynchChecksum, the one member GetOutOfSynchChecksum writes (and nothing reads), is put back:
///   pt=<ticks done> tick=<current tick> ms=<game ms> rng=<physics random seed>
///   oos=<GetOutOfSynchChecksum(kChecksumFlags)> units=<count>/<sum of GetChecksum(3)> ai=<EECPOutOfSynchChecksum>
///   inputs=<user inputs executed>
pub(super) fn checksum() -> Option<Checksum> {
    let handle = gc::globals::get!(gPhysics);
    if handle.is_null() {
        return None;
    }
    // The driver holds the game lock. Retain the session, but never hold a
    // physics object borrow across any of the engine checksum callbacks.
    let (owner, session, saved) = {
        let object = gc::records::physics_obj(handle as usize);
        (object.owner, object.shared.clone(), object.members.mLastOutOfSynchChecksum)
    };
    let checksum = crate::physics::ee_physics_out_of_synch_checksum(handle, false, CHECKSUM_FLAGS);
    gc::records::physics_obj(handle as usize).members.mLastOutOfSynchChecksum = saved;
    let mut units: u32 = 0;
    let mut count: u32 = 0;
    let mut u = h(O::DmWorldFirstUnit, 0, &[]);
    while u != 0 {
        units = units.wrapping_add(h(O::DmUnitChecksum, u as usize, &[3]) as u32);
        count = count.wrapping_add(1);
        u = crate::gamecpp::records::unit_tile_next(u as usize) as i64;
    }
    let physics = session.clock.saved();
    let text = format!(
        "pt={} tick={} ms={} rng={} oos={} units={}/{} ai={} inputs={}\n",
        lu(physics.mNumTicksDone as i64),
        lu(physics.mCurrentTick as i64),
        ld(physics.mGameTime as i64),
        x8(i64::from(session.random.seed())),
        x8(i64::from(checksum)),
        count,
        x8(i64::from(units)),
        // SAFETY: the simulation thread's read (the CT's line)
        x8(i64::from(owner.inspect(std::panic::Location::caller(), ee_sim::ai::checksum))),
        gc::records::physics_obj(handle as usize).members.mInputMessagesProcessed,
    );
    Some(Checksum { owner, text, session })
}

/// Preserve the C text stream's platform line endings while writing records in order.
struct Out<W = std::fs::File>(std::io::BufWriter<W>)
where
    W: std::io::Write;

impl<W: std::io::Write> Out<W> {
    fn push(&mut self, text: &str) {
        use std::io::Write;
        #[cfg(windows)]
        let text = text.replace('\n', "\r\n");
        let _ = self.0.write_all(text.as_bytes());
    }
}

/// Hex in the diagnostic `rawu` and `raw` lines. A unit is a Rust arena object, so its
/// memory image includes padding, inactive enum payloads and private allocator state.
/// Write little-endian fields in declaration order, with zero for absent handles and
/// collection lengths in place of allocator metadata. Preserve floating-point bits.
fn unit_hex(u: &ee_sim::world::unit::Unit, complex: bool) -> String {
    let mut bytes = Vec::with_capacity(if complex { 1024 } else { 128 });
    macro_rules! put {
        ($($value:expr),+ $(,)?) => { $(bytes.extend_from_slice(&$value.to_le_bytes());)+ };
    }
    let r = &u.rts;
    let tile = r.mTile.unwrap_or_default();
    let link = u.tile_node.unwrap_or_default();
    put!(
        u.reference_count,
        r.mTileNode.map_or(0, |h| h.raw()),
        r.mNext.map_or(0, |id| id.to_raw()),
        r.mPrevious.map_or(0, |id| id.to_raw()),
        u8::from(r.mTile.is_some()),
        tile.x,
        tile.y,
        r.mPlayer.map_or(u8::MAX, |id| id.raw()),
        r.mTileX,
        r.mTileY,
        r.mUnitID,
        u8::from(r.mIsQueuedForDelete),
        u8::from(r.mIsEditorSelected),
        u8::from(r.mIsNodeFreed),
        u8::from(r.mIsValid),
        r.mObjectKind.mValue,
        u8::from(r.mInUnitStore),
        u8::from(u.tile_node.is_some()),
        link.next,
        link.prev
    );
    let unit = &u.unit;
    put!(
        unit.mResourceType,
        unit.mHitPoints,
        unit.mResourceAmount,
        unit.mUnitClass.map_or(0, |id| u32::from(id.raw()) + 1),
        unit.mComplexUnit.map_or(0, |id| id.to_raw()),
        unit.mStats.map_or(0, |h| h.raw()),
        u.hidden_flags.load(std::sync::atomic::Ordering::Relaxed)
    );
    if complex {
        let c = &u.complex;
        put!(c.mHeight, c.mInitialContactHeading, c.mOpacity, c.mF21C, c.mF220, c.mLaunchYaw);
        put!(
            c.mOpenFraction,
            c.mHealSearchTimer,
            c.mPushVelocityX,
            c.mPushVelocityY,
            c.mVelocity,
            c.mAnimationFraction
        );
        put!(c.mGrowth, c.mCollisionRadius, c.mCollisionResolutionCount, c.mF24C, c.mSight, c.mCalamityFlags);
        put!(
            c.mNextTriggerTime,
            c.mCurrentResearch,
            c.mAnimation,
            c.mCurrentPhysicsAction,
            c.mCurrentPhysicsOrder,
            c.mFacing
        );
        put!(
            c.mGateDirection,
            c.mNumBuilders,
            c.mCrewHitPoints,
            c.mProductionTime,
            c.mTrailEffectTimer,
            c.mGarrisonCount
        );
        put!(
            c.mGarrisonPopulation,
            c.mFlightTime,
            c.mRegenerationTimer,
            c.mExitingUnitID,
            c.mFormationSlot,
            c.mLastHitPoints
        );
        put!(c.mReloadTimer, c.mCargoRoom, c.mRottingAwayTime, c.mTargetSearchTimer, c.mNumAreaEffects, c.mWakeTimer);
        put!(c.mWorkTimer, c.mPositiveMorale, c.mNegativeMorale, c.mPowerRegenTimer, c.mPower, c.mNumPathRequests);
        put!(c.mIsCollidable, c.mFormationRank, c.mWaterState, c.mAmmunition, c.mWeaponTagPoint, c.mNumOrbitals);
        put!(c.mNumWheels, c.mNumTurretAngles, c.mU2FC, c.mAnimationTime, c.mConversionStartTime, c.mTimesUpdated);
        put!(c.mNextFrame, c.mGrazeTime, c.mGrowTime, c.mNumAttackers, c.mCloaked, c.mPushImmuneUntil);
        put!(c.mCamouflageTimer, c.mU32C, c.mAIState, c.mL334, c.mL338, c.mCollisionState);
        put!(
            c.mExperience,
            u8::from(c.mIsDeletable),
            u8::from(c.mIsCommandable),
            u8::from(c.mIsClearanceGranted),
            u8::from(c.mIsAnimationPaused),
            u8::from(c.mIsPaidFor)
        );
        put!(
            u8::from(c.mIsCloakable),
            u8::from(c.mIsCloaked),
            u8::from(c.mIsDisabled),
            u8::from(c.mIsLocked),
            u8::from(c.mIsTinted),
            u8::from(c.mIsPathDone)
        );
        put!(
            u8::from(c.mHasArrived),
            u8::from(c.mIsBuilt),
            u8::from(c.mIsDetachedFromAI),
            u8::from(c.mIsFiringHigh),
            u8::from(c.mB34F),
            u8::from(c.mIsRegrowing)
        );
        put!(
            u8::from(c.mIsFoundation),
            u8::from(c.mCanBeHidden),
            u8::from(c.mIsCitizen),
            u8::from(c.mIsPacked),
            u8::from(c.mIsSpecialAttack),
            c.mU356
        );
        put!(c.mDisabledReason, c.mPlanetID, c.mU35E, c.mRoll, u8::from(c.mHasShiftQueuedBuild), c.mOrbitals.len());
        put!(
            c.mWheels.len(),
            c.mLauncherClass.map_or(0, |id| u32::from(id.raw()) + 1),
            c.mActiveGroup.map_or(0, |id| id.to_raw()),
            c.mPreviousPart.map_or(0, |id| id.to_raw()),
            c.mNextPart.map_or(0, |id| id.to_raw()),
            c.mHomeBase.map_or(0, |id| id.to_raw())
        );
        put!(
            c.mContainer.map_or(0, |id| id.to_raw()),
            c.mLastAttacker.map_or(0, |id| id.to_raw()),
            c.mOwner.map_or(0, |id| id.to_raw()),
            c.mHolder.map_or(0, |id| id.to_raw()),
            c.mCommand.map_or(0, |h| h.raw()),
            c.mActiveGoal.map_or(0, |id| id.to_raw())
        );
        put!(
            c.mGoalState.map_or(0, |id| id.to_raw()),
            c.mLastResource.map_or(0, |id| id.to_raw()),
            c.mGatheredResource.map_or(0, |id| id.to_raw()),
            c.mMine.map_or(0, |id| id.to_raw()),
            c.mHerd.map_or(0, |h| h.raw()),
            c.mTurretAngles.len()
        );
        put!(
            c.mBehavior.map_or(0, |id| u32::from(id.raw()) + 1),
            c.mBlockingUnit.map_or(0, |id| id.to_raw()),
            c.mSound.map_or(0, |h| h.raw()),
            c.mCollisionTile.mX,
            c.mCollisionTile.mY,
            c.mConversionEffect.mValue,
            c.mHealEffect.mValue
        );
        put!(
            c.mFireEffect.mValue,
            c.mU0DC.x,
            c.mU0DC.y,
            c.mProjectileStart.x,
            c.mProjectileStart.y,
            c.mProjectileStart.z,
            c.mInitialContactLocation.x,
            c.mInitialContactLocation.y,
            c.mInitialContactLocation.z,
            c.mLastMapPosition.x,
            c.mLastMapPosition.y,
            c.mLastMapPosition.z,
            c.mAngularVelocity.yaw,
            c.mAngularVelocity.pitch,
            c.mAngularVelocity.roll
        );
        put!(
            c.mOrientation.yaw,
            c.mOrientation.pitch,
            c.mOrientation.roll,
            c.mColor.red,
            c.mColor.green,
            c.mColor.blue,
            c.mPatrolGroup.map_or(0, |id| id.to_raw()),
            c.mCargo.len(),
            c.mBuildQueue.len(),
            c.mHeldUnits.len()
        );
        put!(
            c.mUnitVariables.len(),
            c.mBoundedPathTiles.len(),
            c.mCitizenBuildQueue.len(),
            c.mIgnoredTargets.len(),
            c.mAreaEffects.items.len(),
            c.mAffectingAreaEffects.items.len()
        );
        let model = &u.physical_model;
        put!(u8::from(u.waypoints.is_some()), u.waypoints.as_ref().map_or(0, |wp| wp.len()));
        for row in model.location.m {
            for component in row {
                put!(component);
            }
        }
        put!(
            model.model.map_or(0, |h| h.to_raw()),
            model.collision_model.index,
            model.collision_model.generation,
            model.scale,
            model.frame,
            u8::from(model.built_volumes.is_some())
        );
        if let Some(v) = model.built_volumes {
            for point in [v.center, v.bbox.bottom_left_front, v.bbox.top_right_back] {
                put!(point.x, point.y, point.z);
            }
            put!(v.radius, v.bbox.width, v.bbox.height, v.bbox.depth);
        }
    }
    const HEX: &[u8] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(HEX[usize::from(byte >> 4)]));
        text.push(char::from(HEX[usize::from(byte & 15)]));
    }
    text
}

fn f(op: O, p: usize, a: &[i64]) -> String {
    hexf(hdd(op, p, a))
}

/// --dump-at / --dump-load (TEST ONLY, the save/load fidelity hunt): the state the checksum line sums, item by item.
/// Reads only (the goals' own out-of-synch checksums are read, as the checksum's flag 0x20 would).
pub fn dump_state(path: &str) {
    let Ok(file) = std::fs::File::create(path) else { return };
    let mut o = Out(std::io::BufWriter::with_capacity(1 << 16, file));
    let Some(Checksum { owner, text, session }) = checksum() else { return };
    o.push("STATE ");
    o.push(&text);
    let physics = session.clock.saved();
    o.push(&format!(
        "physics clock={} tickrandom={} tickstoprocess={}\n",
        hexf(f64::from(physics.mGameClock)),
        ld(i64::from(physics.mTickRandom)),
        physics.mTicksToProcess as i32
    ));
    // the stepped units and the (de)activation queues, in order (EEPWorldHelper's unit order) (ee_sim app active.rs)
    for (l, name) in ee_sim::app::active::StepList::SAVE_ORDER.into_iter().zip(["UPDATE", "ACTIVATE", "DEACTIVATE"]) {
        let ids = owner
            .inspect(std::panic::Location::caller(), |world| ee_sim::app::active_ffi::active_record_ids_in(world, l));
        let mut s = format!("{name} {}:", ids.len());
        for id in ids {
            s.push_str(&format!(" {id}"));
        }
        s.push('\n');
        o.push(&s);
    }
    dump_players(&mut o);
    // the "ai" parts per player and the computer players' timers (ee_sim next_trace.rs)
    // SAFETY: the simulation thread's dump, the world live
    o.push(&String::from_utf8_lossy(&ee_sim::ai::next_game::trace::out_of_synch_dump(owner)));
    o.push(&ee_sim::astar::pm::dump_text(ee_sim::astar::pm::PathDump::Sim)); // the searches in progress, the pending requests, the timers
    let mut u = h(O::DmWorldFirstUnit, 0, &[]) as usize;
    while u != 0 {
        dump_unit(&mut o, owner, u);
        u = crate::gamecpp::records::unit_tile_next(u);
    }
    dump_calamities(&mut o, &session.environment.calamities);
    dump_regions(&mut o);
}

fn dump_players(o: &mut Out) {
    let n = lu(h(O::NumPlayers, 0, &[]));
    for i in 0..n {
        let p = crate::tech_tree::objects::world_player(i64::from(i));
        if p == 0 {
            continue;
        }
        let saved = gc::records::saved(p as usize);
        let mut s = format!(
            "P {i} pop={} eog={} epoch={} res=",
            ld(saved.mPopulationCount as i64),
            ld(saved.mEndOfGameCount as i64),
            ld({
                let t = crate::tech_tree::objects::player_tree(p as usize);
                if t != 0 {
                    crate::tech_tree::objects::current_epoch(t)
                } else {
                    -1
                }
            })
        );
        for r in 0..5 {
            if r != 0 {
                s.push(',');
            }
            s.push_str(&hexf(pl_saved(p).mResourceCaps[RESOURCE_FOOD + r] as f64));
        }
        s.push('\n');
        // the towns (hull, patrol group) and the patrol groups (their points as unit@tile)
        let snapshot = ee_sim::units::player_lists::player_area_snapshot(p as u64);
        for town in snapshot.towns {
            s.push_str(&format!(
                "TOWN {i} {} units={} patrol={} hull=",
                town.id,
                town.units,
                town.patrol.map_or(-1, |id| id as i32)
            ));
            for point in town.hull {
                s.push_str(&format!("{},{} ", ld(point.x as i64), ld(point.y as i64)));
            }
            s.push('\n');
        }
        for group in snapshot.patrols {
            s.push_str(&format!(
                "PATROL {i} {} town={} loop={} points=",
                group.id,
                u8::from(group.town),
                u8::from(group.is_loop)
            ));
            for (id, x, y) in group.points {
                s.push_str(&format!("{id}@{x},{y} "));
            }
            s.push('\n');
        }
        o.push(&s);
    }
    // each player's unit list in its order (save 0.270)
    for i in 0..lu(gc::map::num_players()) {
        let p = crate::gamecpp::records::g_player(i as usize);
        if p == 0 {
            continue;
        }
        let mut s = format!("PLAYERUNITS {i}:");
        let mut u = gc::pobj(p).mFirstUnit.raw();
        while u != 0 {
            s.push_str(&format!(" {}", lu(gc::unit_id(u))));
            u = crate::gamecpp::records::unit_next(u);
        }
        s.push('\n');
        o.push(&s);
    }
}

/// A player's saved numbers (`static_cast<EeUnitsPlayerSaved*>`).
fn pl_saved<'a>(p: usize) -> &'a EeUnitsPlayerSaved {
    gc::records::saved(p)
}

/// `kResourceFood` (ee/EEResourceType.h): the first of the five resources in `mResourceCaps`.
const RESOURCE_FOOD: usize = 2;

/// `(long)unit->mUnitClass->mUnitType`
pub(super) fn unit_type_raw(u: usize) -> i64 {
    gc::records::uc(gc::records::unit_class(u)).mUnitType as i64
}

/// `(unsigned)goal->mKind`
fn goal_kind(owner: &crate::sim_world::WorldCell, goal: usize) -> u32 {
    u32::from(
        owner.inspect(std::panic::Location::caller(), |world| ee_sim::units::goal_obj::goal_kind_at_in(world, goal)),
    )
}

/// Resolve contacts in prepend order under the same arena borrow as the other unit references.
fn append_contacts(s: &mut String, units: &ee_sim::world::unit::Units, unit: &ee_sim::world::unit::Unit) {
    use std::fmt::Write;
    for &handle in unit.contacts() {
        let id = units.get_by_handle(handle).map_or(0, |other| other.rts.mUnitID);
        write!(s, "{id},").unwrap();
    }
}

fn dump_unit(o: &mut Out, owner: &crate::sim_world::WorldCell, u: usize) {
    let player = h(O::DmUnitPlayerId, u, &[]);
    let mut s = format!(
        "U {} type={} player={} hp={} tile={},{}",
        lu(gc::unit_id(u)),
        ld(unit_type_raw(u)),
        ld(player),
        hexf(gc::records::with_unit_in(owner, u, |un| un.unit.mHitPoints) as f64),
        ld(crate::gamecpp::records::rts(u).mTileX as i64),
        ld(crate::gamecpp::records::rts(u).mTileY as i64)
    );
    let c = gc::complex_cast(u);
    let x = crate::gamecpp::records::complex_of_in(owner, c);
    if x == 0 {
        s.push_str("\n  rawu ");
        s.push_str(&gc::records::with_unit_in(owner, u, |unit| unit_hex(unit, false)));
        s.push('\n');
        o.push(&s);
        return;
    }
    let r = crate::gamecpp::records::cx(x);
    let waypoints = h(O::DmCxWpCount, x, &[]);
    s.push_str(&format!(
        " upd={} cmd={} grp={} loc={},{},{} h={} c1={} c2={} wp={} pathdone={} arrived={} vel={} blocked={}",
        lu(r.mTimesUpdated as i64),
        ld(h(O::DmCxCommand, x, &[])),
        i64::from(r.mActiveGroup.is_some()),
        f(O::DmCxLocX, x, &[]),
        f(O::DmCxLocY, x, &[]),
        f(O::DmCxLocZ, x, &[]),
        hexf(f64::from(r.mHeight)),
        x8(h(O::DmComplexChecksum, c, &[1])),
        x8(h(O::DmComplexChecksum, c, &[2])),
        waypoints as u64,
        i64::from(r.mIsPathDone),
        i64::from(r.mHasArrived),
        hexf(f64::from(r.mVelocity)),
        r.mBlockingUnit
            .and_then(|id| {
                gc::records::read_unit_in(owner, gc::records::UnitKey::Id(id), |_, unit| Some(unit.rts.mUnitID))
            })
            .unwrap_or(0)
    ));
    s.push_str(&format!(
        " anim={}/{}/{}/{} reload={}",
        lu(r.mAnimation as i64),
        lu(h(O::DmCxFrame, x, &[])),
        lu(r.mAnimationTime as i64),
        i64::from(r.mIsAnimationPaused),
        ld(i64::from(r.mReloadTimer))
    ));
    s.push_str(" wps="); // the path's points (location, distance, start distance)
    for w in 0..waypoints {
        s.push_str(&format!(
            "{},{},{}/{}/{};",
            f(O::DmCxWpX, x, &[w]),
            f(O::DmCxWpY, x, &[w]),
            f(O::DmCxWpZ, x, &[w]),
            f(O::DmCxWpDistance, x, &[w]),
            f(O::DmCxWpStart, x, &[w])
        ));
    }
    let queues = ld(h(O::DmCxQueues, x, &[]));
    for q in 0..i64::from(queues) {
        for g in 0..h(O::DmCxQueueSize, x, &[q]) {
            let goal = h(O::DmCxGoal, x, &[q, g]) as usize;
            s.push_str(&format!(" g{q}:k{}:{}", goal_kind(owner, goal), x8(h(O::DmGoalOos, goal, &[]))));
        }
    }
    // what the raw bytes hold only as pointers: the contacts, the last attacker, the area effects
    s.push_str("\n  refs contacts=");
    let ae = h(O::DmCxAeCount, x, &[]);
    let affecting = h(O::DmCxAffectingCount, x, &[]);
    let [attacker, unit_owner, holder] =
        gc::records::read_unit_in(owner, gc::records::UnitKey::Handle(x), |world, unit| {
            let units = world.units();
            append_contacts(&mut s, units, unit);
            let cx = &unit.complex;
            Some(
                [cx.mLastAttacker, cx.mOwner, cx.mHolder]
                    .map(|id| id.and_then(|id| units.get(id)).map_or(0, |other| other.rts.mUnitID)),
            )
        })
        .unwrap_or_default();
    s.push_str(&format!(
        " attacker={attacker} owner={unit_owner} holder={holder} ae={}/{}",
        ae as u64, affecting as u64
    ));
    for a in 0..affecting {
        s.push_str(&format!(" {}", lu(h(O::DmCxAffectingUnitId, x, &[a]))));
    }
    for a in 0..ae {
        s.push_str(&format!(" own@{},{}", f(O::DmCxAeX, x, &[a]), f(O::DmCxAeY, x, &[a])));
    }
    s.push_str("\n  raw ");
    s.push_str(&gc::records::with_unit_in(owner, c, |unit| unit_hex(unit, true)));
    s.push('\n');
    let id = lu(gc::unit_id(u));
    o.push(&s);
    for q in 0..i64::from(queues) {
        // each goal's own out-of-synch dump
        for g in 0..h(O::DmCxQueueSize, x, &[q]) {
            o.push(&format!("  unit {id} goal {q}.{g}\n"));
            let goal = h(O::DmCxGoal, x, &[q, g]) as usize;
            o.push(&gc::unit_ai_host::goal_dump(goal));
        }
    }
}

/// the active calamities, in order: their checksum's fields (EECalamity::GetOutOfSynchChecksum) and their units
fn dump_calamities(o: &mut Out, db: &ee_sim::tech::calamity_record::Calamities) {
    if !db.loaded() {
        return;
    }
    let list = db.active_handles();
    for (i, k) in list.into_iter().enumerate() {
        if k == 0 {
            continue;
        }
        let c = *gc::records::ref_of(gc::records::cal_fields(k));
        let links = *gc::records::cal_links(k);
        let target = links.mTargetLocation;
        let tile = gc::records::cal_tile(k);
        let class = db.class(ee_sim::tech::calamity_class::ClassKey::Handle(links.mClass as u64));
        let sum = ee_sim::tech::calamity_record::checksum(&c, [target.x, target.y, target.z], tile);
        let line = format!(
            "CAL {i} class={} sum={} target={},{},{} tile={},{} int={},{} ids={},{} units={},{} player={} \
             bools={}{}{}{}{} floats={},{},{} epi={} alive={} discrete={} elapsed={}\n",
            class.map_or(-1, |row| row.kind),
            x8(i64::from(sum as u32)),
            hexf(target.x as f64),
            hexf(target.y as f64),
            hexf(target.z as f64),
            tile[0],
            tile[1],
            ld(c.mIntPlaceHolder1 as i64),
            ld(c.mIntPlaceHolder2 as i64),
            lu(c.mTargetUnitID as i64),
            lu(c.mOriginatingUnitID as i64),
            lu(super::sim_ops::unit_id(links.mTargetUnit as usize)),
            lu(super::sim_ops::unit_id(links.mCasterUnit as usize)),
            lu(c.mPlayerNumber as i64),
            c.mBoolPlaceHolder1 as i32,
            c.mBoolPlaceHolder2 as i32,
            c.mInitialized as i32,
            c.mHasTargetLocation as i32,
            c.mHasTargetUnit as i32,
            hexf(c.mFloatPlaceHolder1 as f64),
            hexf(c.mFloatPlaceHolder2 as f64),
            hexf(c.mHeight as f64),
            hexf(c.mEpicenterFactor as f64),
            hexf(c.mTimeAlive as f64),
            hexf(c.mDiscreteUpdateTime as f64),
            hexf(c.mTimeElapsedSinceLastUpdate as f64)
        );
        o.push(&line);
    }
}

/// the units of each map region in order (RTSRegionTable: FindImpactUnit and the target searches walk them)
/// (ee_combat regions.rs's saved order: the count, then each region's index, size and ids, -1 for none)
fn dump_regions(o: &mut Out) {
    let map = gc::records::g_rts().mMap as usize;
    if map == 0 {
        return;
    }
    let order = ee_sim::combat::regions::regions_order(crate::rts::map::map(map).unit_regions_ref());
    let mut k = 1;
    while k < order.len() {
        let count = order[k + 1] as usize;
        let mut s = format!("REGION {}:", order[k]);
        for v in &order[k + 2..k + 2 + count] {
            s.push_str(&format!(" {}", if *v != u32::MAX { *v } else { 0 }));
        }
        s.push('\n');
        o.push(&s);
        k += 2 + count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_without_a_live_physics_worker_reads_nothing() {
        assert!(checksum().is_none());
    }

    #[test]
    fn contact_dump_keeps_order_unsigned_ids_and_missing_references() {
        use ee_sim::world::unit::{Unit, Units};
        let mut units = Units::new();
        let mut target = Box::new(Unit::new(true));
        target.rts.mUnitID = u32::MAX;
        let (_, handle) = units.insert(target, false);
        let mut source = Unit::new(true);
        let mut line = String::new();
        append_contacts(&mut line, &units, &source);
        assert!(line.is_empty());
        for other in [0, handle, 1, handle] {
            source.add_contact_head(other);
        }
        append_contacts(&mut line, &units, &source);
        assert_eq!(line, "4294967295,0,4294967295,0,");
    }

    #[test]
    fn hexf_is_the_ucrt_form() {
        assert_eq!(hexf(1.0), "0x1.0000000000000p+0");
        assert_eq!(hexf(1.5), "0x1.8000000000000p+0");
        assert_eq!(hexf(-2.0), "-0x1.0000000000000p+1");
        assert_eq!(hexf(0.1), "0x1.999999999999ap-4");
        assert_eq!(hexf(f64::from(0.1f32)), "0x1.99999a0000000p-4");
        assert_eq!(hexf(0.0), "0x0.0000000000000p+0");
        assert_eq!(hexf(-0.0), "-0x0.0000000000000p+0");
        assert_eq!(hexf(f64::from_bits(1)), "0x0.0000000000001p-1022");
        assert_eq!(hexf(f64::INFINITY), "inf");
        assert_eq!(hexf(1024.0), "0x1.0000000000000p+10");
    }

    #[test]
    fn longs_are_32_bit() {
        assert_eq!(lu(-1), 4_294_967_295);
        assert_eq!(ld(0xffff_ffff), -1);
        assert_eq!(x8(0x1_0000_00ab), "000000ab");
    }

    #[test]
    fn dump_keeps_goal_and_path_text_in_order() {
        let mut out = Out(std::io::BufWriter::new(Vec::new()));
        for part in ["STATE ", "path\n", "unit\n", "goal α\n"] {
            out.push(part);
        }
        let eol = if cfg!(windows) { "\r\n" } else { "\n" };
        assert_eq!(out.0.into_inner().unwrap(), format!("STATE path{eol}unit{eol}goal α{eol}").as_bytes());
    }

    #[test]
    fn unit_hex_reads_fields_without_layout_or_capacity_dependencies() {
        use ee_sim::world::unit::Unit;
        let mut unit = Unit::new(true);
        let simple = unit_hex(&unit, false);
        let full = unit_hex(&unit, true);
        assert!(simple.starts_with("01000000"));
        assert!(full.starts_with(&simple));
        assert!(full.len() > simple.len());
        assert!(full.bytes().all(|b| b.is_ascii_hexdigit()));
        unit.complex.mCargo.reserve(10);
        assert_eq!(unit_hex(&unit, true), full);
        unit.complex.mHeight = -0.0;
        assert_eq!(&unit_hex(&unit, true)[simple.len()..simple.len() + 8], "00000080");
        assert_eq!(unit_hex(&unit, false), simple);
        unit.unit.mHitPoints = -27;
        assert_ne!(unit_hex(&unit, false), simple);
    }
}
