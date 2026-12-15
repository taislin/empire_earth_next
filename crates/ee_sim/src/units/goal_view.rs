//! Direct reads and writes of simulation state for shared goal requests.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::rust_goal::*;
use crate::units::uc_body::{EditTarget, UnitEdit};
use crate::world::{UnitView, WorldView};

pub(super) use super::goal_split::RESOURCE_ANY;
use crate::units::{
    cu_records::RecordQuery,
    goal_split::{Deposit, GatherTime},
};

/// The statement `op` of the goals' host when it is a plain one (None for the C++ table's).
pub(crate) fn goal_view_in(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    op: GoalOp,
    a: u64,
    b: u64,
    io: &mut EeUnitsGoalIo,
) -> Option<i64> {
    // SAFETY: a goal body runs inside the C++ call that handed out the host, which holds the world; the handles are
    // the live objects the C++ dereferenced as such
    {
        if let Some(v) = crate::units::goal_fwd_view::goal_fwd(owner, op, a, b, io) {
            return Some(v);
        }
        match op {
            GoalOp::LineToUnitBlocked => {
                return Some(i64::from(crate::units::uu_line::line_blocked_in_game(a, b)));
            }
            // units round 16 (fork C): the one-call statements
            GoalOp::Regrow => {
                crate::units::eu_more::regrow_forest(&mut crate::units::eu_more::game::Game, a, b);
                return Some(0);
            }
            _ => {}
        }
        let i0 = io.i[0];
        Some(match op {
            GoalOp::FindAction => Query::FindAction(i0 as i32).live(a).unwrap_or(0),
            GoalOp::InteriorTile => Query::InteriorTile(i0 as i32, io.i[1] as i32).live(a).unwrap_or(0),
            GoalOp::ClassTechnology => crate::units::rec::with_class(a, |c| c.technology())?,
            GoalOp::PlayerHasTech => crate::units::rec::with_player(a, |p| i64::from(p.tech_tree().is_some()))?,
            GoalOp::SetWorkTimer => {
                EditTarget::Direct(a).edit(&mut super::eu_more::Game, UnitEdit::WorkTimer(i0 as i32))?;
                0
            }
            GoalOp::SetFireEffect => {
                EditTarget::Direct(a).edit(&mut super::eu_more::Game, UnitEdit::FireEffect(b as u32))?;
                0
            }
            GoalOp::CanMoveOnTerrain => Query::CanMoveOnTerrain(i0 as i32).live(a).unwrap_or(0),
            GoalOp::UnitPlayerId => Query::PlayerId.live(a)?,
            GoalOp::ClassDomains => Query::Domains.live(a)?,
            GoalOp::ClassUnitType => Query::UnitType.live(a)?,
            GoalOp::ClassTable => Query::ClassAt(i0 as i32 as usize).live(a)?,
            GoalOp::UnitPlayer => Query::Player.live(a)?,
            GoalOp::CurrentPlayer => Query::CurrentPlayer.live(a)?,
            GoalOp::NextPart => Query::NextPart.live(a)?,
            GoalOp::ComputerPlayer => Query::ComputerPlayer.live(a)?,
            GoalOp::HasCargo => Query::HasCargo(b).live(a)?,
            GoalOp::FireCargo => {
                let class = Query::Class.live(a)? as u64;
                crate::units::ucn_noted::ee_units_ucn_fire_shot(class, a);
                0
            }
            GoalOp::ActionChanged => {
                let class = Query::Class.live(a)? as u64;
                crate::units::uck_kinds::game::action_changed(class, a);
                0
            }
            GoalOp::FullHitPoints => set_hit_points(a, Query::MaxHitPoints.live(a)?),
            // the one-call members
            GoalOp::BeginAction => {
                let action = i0 as u32 as i32 as i64;
                crate::units::cu_body::start_action(&mut crate::units::cu_body::game::Game::default(), a, action);
                0
            }
            GoalOp::DropPath => {
                crate::units::waypoints::ee_units_waypoints_drop(a);
                0
            }
            GoalOp::ClearGoals => {
                crate::units::cu_life::clear_goals(
                    &mut crate::units::cu_body::game::Game::default(),
                    a,
                    long(b as i64),
                );
                0
            }
            GoalOp::LoadCargo => long(crate::units::cu_cargo::load_cargo(
                &mut crate::units::cu_body::game::Game::default(),
                a,
                b as u64,
                false,
                false,
            )),
            GoalOp::GarrisonUnit => i64::from(crate::units::cu_cargo::garrison_unit(
                &mut crate::units::cu_body::game::Game::default(),
                a,
                b as u64,
            )),
            GoalOp::PlayEffect => {
                crate::units::cu_misc::play_effect(&mut crate::units::cu_body::game::Game::default(), a, long(i0));
                0
            }
            GoalOp::Kill => {
                crate::units::cu_body::kill(&mut crate::units::cu_body::game::Game::default(), a, false, false, false);
                0
            }
            GoalOp::SetHitPoints => set_hit_points(a, long(i0)),
            GoalOp::FaceTarget => {
                crate::units::cu_more::face_target(&mut crate::units::cu_body::game::Game::default(), a, b);
                0
            }
            GoalOp::PartFinished => {
                crate::units::cu_small::part_finished(&mut crate::units::cu_body::game::Game::default(), a);
                0
            }
            GoalOp::SetGathered => {
                crate::units::cu_misc::set_gathered_resource(
                    &mut crate::units::cu_body::game::Game::default(),
                    a,
                    b as u64,
                );
                0
            }
            GoalOp::ReleaseFire => {
                crate::units::cu_misc::release_fire_effect(&mut crate::units::cu_body::game::Game::default(), a);
                0
            }
            GoalOp::CreditGatherer => {
                let change = crate::units::step::UnitStep::live(a, |step| step.credit_gatherer(b));
                change.apply(&mut crate::units::cu_body::game::Game::default(), a);
                0
            }
            GoalOp::DepleteOne => {
                crate::units::eu_body::game::deplete_resource(a, 1);
                0
            }
            _ => return None,
        })
    }
}

fn long(v: i64) -> i64 {
    v as i32 as i64
}

/// `SetHitPoints(value)` of the unit `unit`.
fn set_hit_points(unit: u64, value: i64) -> i64 {
    crate::units::eu_body::game::set_hit_points(unit, value);
    0
}

pub(super) fn class_has_action(class: u64, action: i32) -> bool {
    Query::ClassAction(class, action).live(0).unwrap_or(0) != 0
}

/// Read-only questions for the goal host.
#[derive(Clone, Copy)]
pub(super) enum Query {
    ClassAction(u64, i32),
    FindAction(i32),
    InteriorTile(i32, i32),
    CanMoveOnTerrain(i32),
    PlayerId,
    Domains,
    UnitType,
    ClassAt(usize),
    Player,
    CurrentPlayer,
    NextPart,
    ComputerPlayer,
    HasCargo(u64),
    Class,
    MaxHitPoints,
}

impl RecordQuery for Query {
    type Value = Option<i64>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let u = || UnitView::from_world_handle(world, unit);
        Some(match self {
            Self::ClassAction(class, id) => {
                crate::units::script::class_action(world, world.unit_classes().by_handle(class)?, id) as i64
            }
            Self::FindAction(id) => {
                crate::units::script::class_action(world, u()?.class_in(world)?.unit_class(), id) as i64
            }
            Self::InteriorTile(x, y) => {
                let tile = WorldView::from_world(world)?.map()?.tile(i64::from(x), i64::from(y))?;
                if world.map().is_some_and(|map| {
                    let m = &map.rts;
                    let h = m.mL195610;
                    x + y == m.mL195608 || y - x == h || x + y == m.mL19560C || x - y == h
                }) {
                    0
                } else {
                    tile.handle() as i64
                }
            }
            Self::CanMoveOnTerrain(terrain) => {
                let u = u()?;
                let class = u.class_in(world)?;
                i64::from(crate::units::cls_answers::can_move_on_terrain(
                    &class.unit_class().fields,
                    u.stats().map(|s| &s.upgrade().fields),
                    terrain,
                ))
            }
            Self::PlayerId => i64::from(u()?.player_in(world)?.id()),
            Self::Domains => i64::from(u()?.class_in(world)?.domains()),
            Self::UnitType => u()?.class_in(world)?.unit_type() as i64,
            Self::ClassAt(index) => world.unit_classes().handle_at(index).unwrap_or(0) as i64,
            Self::Player => u()?.player_in(world).map_or(0, |q| q.handle() as i64),
            Self::CurrentPlayer => WorldView::from_world(world)?.current_player().map_or(0, |q| q.handle() as i64),
            Self::NextPart => world.units().handle_of_opt(u()?.next_part_id()) as i64,
            Self::ComputerPlayer => u()?.player_in(world)?.computer_player_handle() as i64,
            Self::HasCargo(handle) => {
                let u = u()?;
                i64::from((0..u.cargo_len()).any(|i| world.units().handle_of_opt(u.cargo_id(i)) == handle))
            }
            Self::Class => u()?.class_in(world)?.handle() as i64,
            Self::MaxHitPoints => u()?.stats()?.max_hit_points(),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct DepositAt(pub u64);
impl RecordQuery for DepositAt {
    type Value = Option<Deposit>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        Deposit::read(world, unit, self.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct GatherFrom(pub u64);
impl RecordQuery for GatherFrom {
    type Value = GatherTime;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        GatherTime::read(world, unit, self.0)
    }
}
