//! Goal and tree-gathering requests answered by unit, class and map operations.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_records::RecordQuery;
use crate::units::rust_goal::GoalOp;
use std::ffi::c_void;

use crate::units::player_units::UnitQuery;
use crate::units::{cu_fwd_view, kinds, rec};

use crate::units::rust_goal::EeUnitsGoalIo;
use crate::units::uai_fwd_view::class_of;

/// Keep pricing and the owner's optional computer modifier from the same
/// world. Emit the cost trace outside the borrow, before applying the modifier.
#[derive(Clone, Copy)]
struct GoalCost(crate::ids::TechNodeId);

impl RecordQuery for GoalCost {
    type Value = (crate::tech::pricing::PreparedCost, Option<crate::cp::player::CostScale>);
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let cost = crate::tech::pricing::PreparedCost::in_world(world, self.0, 0x20);
        let scale = rec::unit_in(world, unit)
            .and_then(|u| world.player_by_handle(rec::player_handle_in(world, u.rts.mPlayer)))
            .and_then(|p| p.computer.as_deref())
            .map(|cp| cp.fields.cost_scale());
        (cost, scale)
    }
}

fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

fn read_unit<R>(unit: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    crate::units::rec::with_unit(unit, f)
}

/// The answer of the goals' host's statement `op` when its member's body is Rust (None: the C++ host's).
pub(crate) fn goal_fwd(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    op: GoalOp,
    a: u64,
    b: u64,
    io: &mut EeUnitsGoalIo,
) -> Option<i64> {
    {
        Some(match op {
            // units round 20 (fork C): the unit's Dereference (its count, cu_fwd_view.rs) and the owner's patrol group
            // (player_body.rs)
            GoalOp::Reference => {
                crate::units::cu_fwd_view::unit_reference(a);
                0
            }
            GoalOp::CalamityPlace => {
                let (class, player) = crate::units::player_units::UnitQuery::Unit(b)
                    .read(|w, unit| {
                        let class = usize::try_from(io.i[2])
                            .ok()
                            .and_then(|index| w.unit_classes().handle_at(index))
                            .unwrap_or(0);
                        let owner = w.units().get_by_handle(unit).and_then(|u| u.rts.mPlayer);
                        (class, rec::player_handle_in(w, owner))
                    })
                    .unwrap_or_default();
                crate::units::uu_ffi::ee_units_uu_step_aside(0, class, player, io.i[0] as i32, io.i[1] as i32, 1);
                0
            }
            GoalOp::CreateUnitCalamity | GoalOp::CreateLocationCalamity | GoalOp::CreateGlobalCalamity => {
                use crate::tech::calamity_record::{CastOrder, CastTarget};
                let (target, player) = match op {
                    GoalOp::CreateUnitCalamity => (CastTarget::Unit(io.i[2] as u32), io.i[3]),
                    GoalOp::CreateLocationCalamity => (CastTarget::Location(io.i[2] as i32, io.i[3] as i32), io.i[4]),
                    _ => (CastTarget::Global, io.i[3]),
                };
                let order = CastOrder { class: io.i[0] as u32, caster: io.i[1] as u32, player: player as u32, target };
                let pending = match owner {
                    Some(owner) => owner.inspect(|world| order.prepare(world)),
                    None => crate::scenario::world_views::read_world(|world| order.prepare(world)),
                };
                i64::from(pending.is_some_and(|cast| cast.execute()))
            }
            GoalOp::ResetSavedGroup => {
                crate::units::player_stats::series(crate::units::player_units::Roster::OwnerOf(a), 6).raise(1);
                0
            }
            GoalOp::CanCastAt => {
                use crate::tech::calamity_cast_world::Cast;
                let cast = UnitQuery::Unit(b).read(|world, caster| Cast::prepare(world, [a, caster, 0])).flatten();
                let tile = [io.i[0] as u32, io.i[1] as u32];
                i64::from(cast.is_some_and(|cast| cast.check(&[0.; 3], tile, true) == 0))
            }
            GoalOp::SpaceWall => {
                crate::units::uu_body::space_energy_wall(&mut crate::units::uu_body::game::host(), a, false);
                0
            }
            GoalOp::ScaledCost => {
                let node = crate::tech::tree_objects::from_handle(b as i64).expect("a live tech node");
                let (pricing, computer) = GoalCost(node).live(a);
                let cost = pricing.resource(io.i[0] as i32, 1.0);
                i64::from(computer.map_or(cost, |scale| scale.apply(cost)))
            }
            GoalOp::CpActiveGroup => {
                crate::units::host_fwd::with_player(a, |pl| pl.objects.mActiveGroup.raw() as i64).unwrap_or(0)
            }
            GoalOp::HighTechTools => {
                let epoch = crate::units::host_fwd::unit_epoch(a);
                i64::from(crate::units::host_fwd::epoch_high_tech_tools(epoch))
            }
            GoalOp::PostUnloadClass => {
                crate::units::host_fwd::unit_media(a, false, true);
                0
            }
            GoalOp::NotifyGroup => {
                crate::units::group_host::notify_group(a, [io.f[0], io.f[1], io.f[2]]);
                0
            }
            GoalOp::Dereference => {
                crate::units::cu_fwd_view::unit_dereference(a);
                0
            }
            GoalOp::PlayerGroup => {
                use crate::units::player::PlayerQuery;
                crate::units::player_body::PatrolById(b as u32).query(crate::units::player_units::Roster::OwnerOf(a))
                    as i64
            }
            GoalOp::FacesTarget => {
                i64::from(crate::units::ucn_noted::ee_units_ucn_faces_target(class_of(a), a, b, false))
            }
            GoalOp::FacesPoint => {
                i64::from(crate::units::ucn_noted::ee_units_ucn_faces_point(class_of(a), a, io.f[0], io.f[1], false))
            }
            // `gContinentManager.GetPathAreaAt(unit)`
            GoalOp::PathAreaAt => {
                let r = crate::astar::world_view::cm()?;
                r.unit_area_at(crate::astar::cm_queries::CmArea::PathArea, a) as i64
            }
            // `FindUnloadTiles(unit, &tiles[0], &tiles[1], &tiles[2], &tiles[3])` (tiles in `io.i[0..8]`)
            GoalOp::TransportUnloadTiles | GoalOp::AirplaneUnloadTiles => {
                let dest = [io.i[0] as i32, io.i[1] as i32];
                let mut out_unload = [io.i[2] as i32, io.i[3] as i32];
                let mut out_first = [io.i[4] as i32, io.i[5] as i32];
                let mut out_tile = [io.i[6] as i32, io.i[7] as i32];
                crate::units::ucn_noted::ee_units_ucn_unload_tiles(
                    class_of(a),
                    a,
                    dest,
                    &mut out_unload,
                    &mut out_first,
                    &mut out_tile,
                );
                io.i[2] = out_unload[0] as i64;
                io.i[3] = out_unload[1] as i64;
                io.i[4] = out_first[0] as i64;
                io.i[5] = out_first[1] as i64;
                io.i[6] = out_tile[0] as i64;
                io.i[7] = out_tile[1] as i64;
                0
            }
            GoalOp::FindStorage => {
                crate::units::ucn_noted::ee_units_ucn_find_storage(class_of(a), a, io.i[0] != 0) as i64
            }
            // units round 21 (fork B): GoalOp's one-call statements and record reads
            GoalOp::FindComplex | GoalOp::FindPlain => {
                let complex = matches!(op, GoalOp::FindComplex);
                match owner {
                    Some(owner) => owner.inspect(|w| {
                        let lookup = if complex {
                            crate::units::ffi::UnitLookup::Live
                        } else {
                            crate::units::ffi::UnitLookup::Held
                        };
                        w.unit_ids.resolve(a as u32, lookup) as i64
                    }),
                    None => {
                        let query =
                            if complex { UnitQuery::WorldComplex(a as u32) } else { UnitQuery::WorldId(a as u32) };
                        query.read(|_, unit| unit as i64).unwrap_or_default()
                    }
                }
            }
            GoalOp::InContactRange => i64::from(crate::combat::cg_query::cgq_in_contact_range(a, b, io.f[0])),
            GoalOp::FindNearbyTarget => {
                crate::units::uu_body::find_nearby_target(&mut crate::units::uu_body::game::host(), a) as i64
            }
            GoalOp::IsTransport => i64::from(crate::units::uc_is::is_transport(class_of(a))),
            GoalOp::TransportCanUnloadAt => {
                let (x, y) = (io.i[0] as i32 as i32, io.i[1] as i32 as i32);
                i64::from(crate::units::ucn_noted::ee_units_ucn_can_unload_at(class_of(a), a, x, y))
            }
            GoalOp::TileFree => i64::from(crate::units::uc_rest::tile_free(
                &mut crate::units::uc_body::game::Game::default(),
                io.i[0] as u32,
                io.i[1] as u32,
            )),
            // `FindUnloadNear(unit, unit->GetCargo(0), &tiles[0], &tiles[1], &tiles[2])` (tiles in `io.i[0..6]`)
            GoalOp::CanUnloadAtPoint => {
                let t0 = [io.i[0] as i32, io.i[1] as i32];
                let t1 = [io.i[2] as i32, io.i[3] as i32];
                let t2 = [io.i[4] as i32, io.i[5] as i32];
                let (cargo, class) = rec::with_unit_and_class(a, |world, u, class| {
                    (world.units().handle_of_opt(u.complex.mCargo[0]), class.map_or(0, |c| c.as_handle()))
                })
                .unwrap_or_default();
                let ok = crate::units::ucn_noted::ee_units_ucn_can_unload_near(class, a, cargo, t0, t1, t2);
                i64::from(ok)
            }
            GoalOp::UnloadAt => {
                let (x, y) = (io.i[0] as i32 as i64, io.i[1] as i32 as i64);
                crate::units::uck_dispatch::game::unload_at(class_of(a), a, x, y);
                0
            }
            GoalOp::TransportCanLoad => i64::from(crate::units::ucn_noted::ee_units_ucn_can_load(class_of(a), a, b)),
            GoalOp::GroupNumUnits => crate::units::group_host::ee_units_group_len(a as usize as *mut _) as i64,
            GoalOp::GroupClear => {
                crate::units::group_obj::clear(&mut crate::units::group_host::GameGroups, a as usize as *mut _);
                0
            }
            GoalOp::CitizenFindStorage => {
                crate::units::ucn_noted::ee_units_ucn_find_storage(class_of(a), a, io.i[0] != 0) as i64
            }
            GoalOp::NextTree => crate::units::uu_gather_tree::game::ee_units_gather_next_tree(a, b) as i64,
            GoalOp::SetAttackGoal => {
                let goal = crate::units::uai_fwd_view::new_attack(a, b, io.i[0] != 0);
                crate::units::goals::ee_units_unit_set_goal(a, goal as u64, true, 0);
                0
            }
            // `mWaypoints.back().mLocation` into `f[0..3]`
            GoalOp::LastWaypoint => {
                let loc = match owner {
                    Some(owner) => owner.inspect(|w| {
                        rec::unit_in(w, a)
                            .and_then(|u| u.waypoints.as_deref().and_then(|wps| wps.back().map(|wp| wp.location)))
                    }),
                    None => {
                        read_unit(a, |u| u.waypoints.as_deref().and_then(|w| w.back().map(|wp| wp.location))).flatten()
                    }
                }
                .expect("the unit's path has a last waypoint");
                io.f[..3].copy_from_slice(&loc);
                0
            }
            GoalOp::CheckButtons => {
                crate::units::player_rest::media_check(
                    &mut crate::units::player_rest::game::Game,
                    a as u64,
                    io.i[0] as i32,
                    true,
                );
                0
            }
            GoalOp::LoadClassMedia => {
                let kind = rec::with_unit_class(b, |_, c| c.fields.mUnitType as u64).unwrap_or(0);
                crate::units::player_rest::media_check(
                    &mut crate::units::player_rest::game::Game,
                    cu_fwd_view::owner(a),
                    kind as i32,
                    false,
                );
                0
            }
            GoalOp::LoadMedia => {
                crate::units::unit_calls::game::load_media(a, false);
                0
            }
            GoalOp::NearestSite => crate::units::player_body::nearest_construction_site(
                &mut crate::units::group_host::GameGroups,
                cu_fwd_view::owner(a),
                a,
            ) as i64,
            GoalOp::CanProduce => {
                let tech = rec::with_unit_class(b, |_, c| c.fields.mTechnology).unwrap_or(0);
                let owner = p(cu_fwd_view::owner(a));
                let ok = crate::units::player_kind::can_produce(owner as u64, (tech, 0x20, 1), true, 3, None);
                i64::from(ok)
            }
            // units round 21 (fork G): `EEPlayerRefs(a->mPlayer)`'s CAN_AFFORD_REPAIR of target b for unit a
            GoalOp::CanAffordRepair => {
                let Some(refs) = crate::units::player::refs_of(cu_fwd_view::owner(a)) else { return Some(0) };
                i64::from(refs.economy(|e| e.can_repair((b, a), io.i[0] as u32)))
            }
            GoalOp::Pay => {
                crate::units::player_kind::ee_units_player_pay(p(a), p(b), 0x20, io.f[0]);
                0
            }
            GoalOp::AddResource => {
                let (i, n) = (io.i[0] as u32 as i32, io.i[1] as i32);
                crate::units::player_kind::ee_units_player_add_resource(p(cu_fwd_view::owner(a)), i, n);
                0
            }
            // `ee_units_eu_take_hit(a, b, UMFloatToLong(b->mStats->mAttack), 0, 1)`
            GoalOp::TakeHit => {
                let damage =
                    ee_base::math::um::lrintf(crate::units::cu_records::FloatField::Attack.live(b)) as i32 as i64;
                crate::units::eu_hit::game::ee_units_eu_take_hit(p(a), p(b), damage, 0, 1);
                0
            }
            GoalOp::InWorkReach => i64::from(crate::combat::cg_query::cgq_in_work_reach(a, b)),
            GoalOp::NoticeForeignUnit => {
                crate::units::uai_fwd_view::notice_foreign(cu_fwd_view::owner(a), b);
                0
            }
            GoalOp::IsHuman => crate::units::cu_records::Query::IsHuman.live(a),
            GoalOp::AreaRandomPoint => {
                let at = match owner {
                    Some(owner) => crate::astar::cm_inline::continent_point_in(owner, a),
                    None => crate::scenario::world_views::read_world(|w| {
                        crate::astar::cm_inline::ContinentSample::read(w, a)
                    })
                    .draw(),
                };
                io.i[0] = at.mX as i32 as i64;
                io.i[1] = at.mY as i32 as i64;
                0
            }
            // `gSpaceUnloadSoundID` (0x4c8fa8, the teleporter's unload sound: never written)
            GoalOp::SpaceUnloadSound => 498,
            // container `b`'s transport class's `FindBoardingLocation(a, b, f[0..3], &f[3..6])`
            GoalOp::BoardingFind => {
                let at = [io.f[0], io.f[1], io.f[2]];
                let mut out = [io.f[3], io.f[4], io.f[5]];
                crate::units::ucn_noted::ee_units_ucn_boarding_location(class_of(b), a, b, &at, &mut out);
                io.f[3..6].copy_from_slice(&out);
                0
            }
            GoalOp::SelectNextResource | GoalOp::LookupResourceOfKind => {
                let (class, category) =
                    rec::with_unit_class(a, |_, c| (c.as_handle(), c.fields.mCategory)).unwrap_or_default();
                if op == GoalOp::SelectNextResource {
                    crate::units::uc_rest::find_next_resource(
                        &mut crate::units::uc_body::game::Game::default(),
                        class,
                        a,
                        |center, range| {
                            crate::units::ucn_noted::ee_units_ucn_resource_of_kind(
                                class,
                                category,
                                a,
                                center,
                                b,
                                range,
                                io.i[0] as u32,
                                &io.list,
                                true,
                            )
                        },
                    ) as i64
                } else {
                    crate::units::ucn_noted::ee_units_ucn_resource_of_kind(
                        class,
                        category,
                        a,
                        b,
                        io.i[3] as u64,
                        io.i[0] as i32,
                        io.i[1] as u32,
                        &io.list,
                        io.i[2] != 0,
                    ) as i64
                }
            }
            GoalOp::SurroundingFill => {
                let tiles = crate::units::uu_host::surrounding_tiles_of(class_of(a), a, 1);
                io.tiles.extend(tiles.into_iter().map(|[x, y]| (x, y)));
                0
            }
            GoalOp::FindRendezvous => {
                let mut out_transport = [io.i[0] as i32, io.i[1] as i32];
                let mut out_unit = [io.i[2] as i32, io.i[3] as i32];
                let (class, cat) =
                    rec::with_unit_class(a, |_, c| (c.as_handle(), c.fields.mCategory)).unwrap_or_default();
                let class = if kinds::class_kinds_of(cat) & kinds::EE_CLASS_KIND_TRANSPORT != 0 { class } else { 0 };
                crate::units::ucn_noted::ee_units_ucn_rendezvous_tiles(
                    class,
                    &io.list,
                    a,
                    &mut out_transport,
                    &mut out_unit,
                );
                io.i[0] = out_transport[0] as i64;
                io.i[1] = out_transport[1] as i64;
                io.i[2] = out_unit[0] as i64;
                io.i[3] = out_unit[1] as i64;
                0
            }
            GoalOp::GateSidePart => i64::from(crate::combat::cg_context::side_part(a)?),
            // area `a`'s `GetHullBounds()`' sides; `GetContinentAt(a)` as an area
            GoalOp::AreaTop | GoalOp::AreaBottom | GoalOp::AreaLeft | GoalOp::AreaRight => {
                let read = |w: &crate::World| {
                    crate::astar::objects::area_ref_in(w.areas(), w.towns(), a).map(|r| r.area.hull_bounds)
                };
                let bounds = match owner {
                    Some(owner) => owner.inspect(read),
                    None => crate::scenario::world_views::read_world(read),
                };
                bounds.map_or(0, |bounds| match op {
                    GoalOp::AreaTop => bounds.top as i64,
                    GoalOp::AreaBottom => bounds.bottom as i64,
                    GoalOp::AreaLeft => bounds.left as i64,
                    _ => bounds.right as i64,
                })
            }
            GoalOp::ContinentAt => crate::units::host_fwd::cm().unit_continent_at(a) as i64,
            GoalOp::TileVisible => i64::from(
                crate::units::player_units::UnitQuery::Unit(a)
                    .read(|world, unit| crate::units::tile_sight::VisibleTile(b).for_owner(world, unit))
                    .unwrap_or(false),
            ),
            GoalOp::SpaceMap => i64::from(crate::units::host_fwd::is_space_map()),
            // player a's event at unit b's tile, text i[0]
            GoalOp::AddEvent => {
                let (tx, ty) = rec::with_unit(b, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0));
                crate::units::host_fwd::add_event(a, tx, ty, crate::units::host_fwd::NO_SOURCE, 2, io.i[0] as i32);
                0
            }
            GoalOp::RestoreTarget { complex } => {
                crate::units::world_save::restore_goal_target(a as u32, complex) as i64
            }
            _ => return None,
        })
    }
}
