//! TEST ONLY: game operations for EE-SIM. Screen actions go through the models
//! in [`super::sim_host`]. The remaining operations access simulation records.

use crate::gamecpp as gc;
use ee_base::math::types::GeTransformation;
use std::ffi::c_void;

/// The host operations (`p` the object, `a` and `f` the integer and float arguments, `s` a text). A pointer is
/// answered as an integer.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeSimDriverSim {
    // the physics and the world
    NumPlayers = 20,
    PlayerSetStance,

    PlayerAddPendingUnits,
    SendToAllAndWait,
    DerefMessage,
    // the platform switches
    SetScenarioDialogs,
    // the units
    UnitIsBuilding,
    UnitType,
    ComplexOnMap,
    ComplexAttack,
    ComplexIsPriest,
    ComplexPosition = Self::ComplexIsPriest as u32 + 2,
    ComplexSetGoal,
    SearchAlongList,
    NewAttackUnit,
    NewAttackGround,
    // the unit classes
    ClassCreateUnit = Self::NewAttackGround as u32 + 4,
    ClassLaunchProjectile,
    ClassStep,
    ClassWaterImpact,
    ClassGroundImpact,
    // the capture and its sweeps
    DialogShowing = Self::ClassGroundImpact as u32 + 4,
    ShowDialogMessage,
    // the map's sight (the app sweep)
    MapAddSight,
    MapRemoveSight,
    MapFogSeen,
    // the state dump (dump.rs)
    DmWorldFirstUnit = Self::MapFogSeen as u32 + 6,
    DmUnitChecksum,
    DmComplexChecksum,

    DmUnitPlayerId = 66,
    DmCxCommand,
    DmCxWpCount,
    DmCxFrame,
    DmCxQueues,
    DmCxQueueSize,
    DmCxGoal,
    DmGoalOos,
    DmCxAeCount = 78,
    DmCxAffectingCount,
    DmCxAffectingUnitId,
    DmCxLocX = Self::DmCxAffectingUnitId as u32 + 10,
    DmCxLocY,
    DmCxLocZ,
    DmCxWpX,
    DmCxWpY,
    DmCxWpZ,
    DmCxWpDistance,
    DmCxWpStart,
    DmCxAeX,
    DmCxAeY,
}

use EeSimDriverSim as O;

/// cbindgen:ignore
mod sys {

    pub(crate) use ee_sim::units::uu_search::game::ee_units_sr_search_along_list;
}

fn call(op: O, p: usize, a: &[i64], f: &[f32], _s: Option<&str>) -> i64 {
    let mut ai = [0i64; 6];
    ai[..a.len()].copy_from_slice(a);
    let mut fi = [0f32; 4];
    fi[..f.len()].copy_from_slice(f);
    direct(op, p, &ai, &fi).unwrap_or(0)
}

/// The operations whose C++ was a forwarder to Rust or a read of a member in a Rust record: answered here with the
/// same call the C++ made (`None`: the C++ host's, EETestFixture.cpp).
fn direct(op: O, p: usize, a: &[i64; 6], f: &[f32; 4]) -> Option<i64> {
    use gc::records as rec;
    let cpp = p as *mut c_void;
    let r = match op {
        // the world, the network, the scenario
        O::NumPlayers => rec::g_rts().mNumPlayers as i64,
        O::SendToAllAndWait => {
            ee_net::net::ffi_server::ee_net_sv_send_to_all_and_wait(gc::net::global().server, cpp as usize, 15000, 12);
            0
        }
        O::DerefMessage => {
            crate::lle::nemsg::release(p);
            0
        }
        O::ShowDialogMessage => {
            crate::sim_world::WorldScope::with_current(|scope| {
                crate::physics::show_dialog(
                    scope.owner.expect("live scenario owner"),
                    scope.view().expect("live scenario world"),
                )
            });
            0
        }
        // the units and their classes (the records; the class bodies' dispatch)
        O::UnitIsBuilding => {
            // EEUnitClass::IsBuilding: the class body table's row by category (ee/EEUnitKind.h EEClassBody)
            let category = rec::uc(rec::unit_class(p)).mCategory;
            i64::from(ee_sim::units::cls_dispatch::is_building(category as usize))
        }
        O::UnitType => rec::uc(rec::unit_class(p)).mUnitType as i32 as i64,
        O::ComplexOnMap => i64::from(rec::rts(p).mTileNode.is_some()),
        O::ComplexIsPriest => i64::from(ee_sim::units::uc_is::is_priest(rec::unit_class(p) as u64)),
        O::ComplexPosition => crate::gamecpp::gameops_direct::un_position(p, &[a[0]], &[]),
        O::ComplexSetGoal => {
            ee_sim::units::goals::ee_units_unit_set_goal(p as u64, a[0] as u64, false, 0);
            0
        }
        O::SearchAlongList => {
            sys::ee_units_sr_search_along_list(p as u64, a[0] as i32, a[1] as i32, f[0]);
            0
        }
        O::NewAttackUnit => crate::gamecpp::gameops_direct::new_attack_unit(p, &[a[0], 0, 0], &[]),
        O::NewAttackGround => crate::gamecpp::gameops_direct::new_attack_ground(0, &[f.as_ptr() as i64, 0], &[]),
        O::ClassCreateUnit => ee_sim::units::uck_dispatch::game::create_unit(
            p as u64,
            a[3] as u64,
            [a[0] as i32, a[1] as i32],
            a[2] as i32,
            false,
        ),
        O::ClassLaunchProjectile => {
            ee_sim::units::uck_dispatch::game::launch_projectile(p as u64, a[0] as u64, [f[0], f[1], f[2]]);
            0
        }
        O::ClassWaterImpact | O::ClassGroundImpact => {
            i64::from(ee_sim::units::uck_dispatch::game::check_impact(p as u64, a[0] as u64, op == O::ClassWaterImpact))
        }
        // the map's sight (EEMap::AddSight, RemoveSight, FogSeen of the world's map)
        O::MapAddSight | O::MapRemoveSight => {
            ee_sim::units::tile_sight_host::sight_near(p as u64, [f[0], f[1]], f[2], a[0] != 0, op == O::MapAddSight);
            0
        }
        O::MapFogSeen => {
            ee_sim::units::tile_sight_host::fog_seen(p as u64);
            0
        }
        // the state dump's (dump.rs)
        O::DmUnitChecksum => {
            let c = gc::complex_cast(p);
            if c == 0 {
                0
            } else {
                i64::from(ee_sim::units::cu_life::get_checksum(
                    &mut ee_sim::units::cu_body::game::Game::default(),
                    c as u64,
                    a[0] as u32,
                ) as i32 as u32)
            }
        }
        O::DmComplexChecksum => i64::from(ee_sim::units::cu_life::get_checksum(
            &mut ee_sim::units::cu_body::game::Game::default(),
            cpp as u64,
            a[0] as u32,
        ) as i32 as u32),
        O::DmUnitPlayerId => {
            let pl = rec::unit_player(p);
            if pl == 0 {
                -1
            } else {
                rec::pl_rts_mut(pl).mPlayerID as i64
            }
        }
        O::DmWorldFirstUnit => {
            rec::read_unit(rec::UnitKey::FirstPlaced, |_, u| Some(u.as_handle() as i64)).unwrap_or_default()
        }
        O::DmGoalOos => {
            let r = ee_sim::units::goal_obj::invoke(p as u64, ee_sim::units::rust_goal::GoalAction::Checksum, (0, 0));
            i64::from(r as i32 as u32)
        }
        _ => return crate::test_fixture::sim_direct(op, p, a, f),
    };
    Some(r)
}

/// `u != NULL ? u->GetUnitID() : 0` (the record's id).
pub(super) fn unit_id(u: usize) -> i64 {
    if u == 0 {
        0
    } else {
        gc::records::rts(u).mUnitID as i64
    }
}

/// The complex unit's physical model's location (`mPhysicalModel.GetLocation()`, copied).
pub fn location(cx: usize) -> GeTransformation {
    gc::records::with_unit(cx, |unit| unit.physical_model.location)
}

/// The float operations answered here (as [`direct`]).
fn direct_float(op: O, p: usize, a: &[i64; 6]) -> Option<f64> {
    use gc::records as rec;
    Some(match op {
        O::ComplexAttack => f64::from(rec::stats(ee_sim::ids::StatsHandle::opt_raw(rec::un(p).mStats)).mAttack),
        O::DmCxLocX => f64::from(location(p).m[0][3]),
        O::DmCxLocY => f64::from(location(p).m[1][3]),
        O::DmCxLocZ => f64::from(location(p).m[2][3]),
        _ => return crate::test_fixture::sim_direct_float(op, p, a),
    })
}

/// An operation with integer arguments.
pub fn h(op: O, p: usize, a: &[i64]) -> i64 {
    call(op, p, a, &[], None)
}

/// An operation with integer and float arguments.
pub fn hf(op: O, p: usize, a: &[i64], f: &[f32]) -> i64 {
    call(op, p, a, f, None)
}

/// An operation with a text.
pub fn hs(op: O, p: usize, s: &str) -> i64 {
    call(op, p, &[], &[], Some(s))
}

/// A float (a C++ float, widened).
pub fn hd(op: O, p: usize, a: &[i64], f: &[f32]) -> f32 {
    let _ = f;
    let mut ai = [0i64; 6];
    ai[..a.len()].copy_from_slice(a);
    direct_float(op, p, &ai).unwrap_or(0.0) as f32
}

/// A double (a C++ float or double, as the C++ widened it).
pub fn hdd(op: O, p: usize, a: &[i64]) -> f64 {
    let mut ai = [0i64; 6];
    ai[..a.len()].copy_from_slice(a);
    direct_float(op, p, &ai).unwrap_or(0.0)
}

pub use crate::frame::FrameGuard as UiLock;
