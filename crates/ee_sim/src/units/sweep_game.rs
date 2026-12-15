//! Commands issued by the EE-SIM unit and active-group capture profiles.
//! Each goal receives its own position; there is no shared scratch buffer.
#![cfg(not(test))]

use crate::units::{
    ag_sweep::{ActiveGroups, GroupCapture},
    group_host::GameGroups,
    group_obj as go,
    unit_sweep::{Order, PlacementHost, Producer, UnitOrders},
};

use crate::units::goal_calls as goals;
pub(super) struct Game;
pub(super) struct UnitSweepHost<'a>(pub &'a dyn crate::world::game_hooks::GameWorld);

/// `EEUnit::GetPosition(out)`: a complex unit's location, else its tile's centre at the tile's height.
fn position(unit: u64) -> [f32; 3] {
    crate::world::RecordRead::scope(|t| {
        let Some(u) = crate::units::rec::unit_view(t, unit) else { return [0.0; 3] };
        if u.is_complex() {
            return u.location();
        }
        let (x, y) = u.tile_xy();
        [x as f32 + 0.5, y as f32 + 0.5, u.tile().map_or(0.0, |tile| tile.height())]
    })
}

impl PlacementHost for UnitSweepHost<'_> {
    fn create_unit(&mut self, class: u64, player_id: i32, (x, y): (i64, i64)) -> u64 {
        crate::units::uck_dispatch::game::create_unit(class, 0, [x as i32, y as i32], player_id, false) as u64
    }
    fn add_pending(&mut self, player: u64) {
        crate::units::player_units::add_pending_units(player, false, true);
    }
    fn flush_placements(&mut self) {
        crate::units::placement::flush_in(self.0);
    }
    fn place_on_ground(&mut self, unit: u64) {
        crate::units::cu_more::game::place_unit_on_ground(unit);
    }
}
impl UnitOrders for UnitSweepHost<'_> {
    fn produce(&mut self, producer: Producer, class: u64) -> bool {
        crate::units::uc_produce::produce_unit(
            &mut crate::units::uc_body::game::Game::default(),
            producer.class,
            producer.unit,
            class,
            false,
        )
    }
    fn order(&mut self, unit: u64, order: Order) {
        let goal = match order {
            Order::Attack(target) => goals::attack(true, unit, target, false),
            Order::Move([x, y, z]) => goals::ee_units_goal_new_location(false, x, y, z, true, false, 0.0, false, 0),
        };
        crate::units::goals::ee_units_unit_set_goal(unit, goal, false, 0);
    }
}

impl GroupCapture for Game {
    fn move_goal(&mut self, [x, y, z]: [f32; 3], yaw: f32) -> u64 {
        goals::ee_units_goal_new_location(true, x, y, z, true, yaw != 0.0, yaw, false, 0)
    }
    fn move_together(&mut self, goal: u64, together: bool) {
        goals::set_group_movement(goal, together);
    }
    fn goal_sample(&mut self, goal: u64) -> (u8, u32, [f32; 3]) {
        crate::units::goal_obj::capture_location(goal)
    }
}
impl ActiveGroups for Game {
    fn create_group(&mut self, player: u64) -> u64 {
        go::new(&mut GameGroups, crate::world::group::GroupKind::Active, player, 0) as u64
    }
    fn add_member(&mut self, group: u64, unit: u64) {
        go::add_member(&mut GameGroups, group as go::G, unit, true);
    }
    fn set_formation(&mut self, group: u64, source: crate::formations::units::FormationSource) {
        go::set_formation(group, source);
    }
    fn set_goal(&mut self, group: u64, goal: u64, queued: bool) {
        go::set_goal(&mut GameGroups, group as go::G, goal, queued);
    }
    fn enqueue_and_plan(&mut self, group: u64, markers: super::ag::MarkerSender) {
        use super::group_obj::GroupHost;
        let player = GameGroups.inspect(|w, _| go::player_of_in(w, group));
        crate::units::group_host::with_lists(player, |groups| groups.pending.push(group));
        crate::units::ag_host::ee_units_ag_plan(markers, group);
    }
    fn tell(&mut self, group: u64, unit: u64) {
        let at = position(unit);
        go::tell_group(&mut GameGroups, group as go::G, unit, at);
    }
    fn attack_unit(&mut self, unit: u64, target: u64) -> u64 {
        goals::attack(true, unit, target, false)
    }
    fn attack_ground(&mut self, point: [f32; 3]) -> u64 {
        goals::attack_ground(true, point)
    }
    fn gather(&mut self, resource: u64, storage: u64) -> u64 {
        goals::gather(true, resource, storage)
    }
    fn heal(&mut self, target: u64) -> u64 {
        goals::heal(true, target)
    }
    fn explore(&mut self) -> u64 {
        goals::explore(true)
    }
    fn unload(&mut self, unit: u64, (x, y): (i64, i64)) -> u64 {
        // Retain the original point buffer's float conversion before encoding the tile.
        goals::unload(true, unit, [x as f32 as i32, y as f32 as i32])
    }
    fn patrol(&mut self, patrol: u64) -> u64 {
        use super::goal_obj::{initialize, GoalMutation, GoalSeed};
        use super::rust_goal::{EeUnitsGoalIo, GoalAction, GOAL_PATROL};
        struct TownPatrol(u64);
        impl GoalMutation for TownPatrol {
            type Pending = (u64, u64);
            fn prepare_in(self, world: &mut crate::World, registered: bool) -> Self::Pending {
                let last = super::patrol_group::last_in(world.patrol_groups(), self.0);
                let goal = GoalSeed::Bare(GOAL_PATROL).insert_in(world, true, registered).expect("a resolved patrol");
                (goal, last)
            }
        }
        let (service, (goal, last)) = TownPatrol(patrol).commit();
        initialize(service, goal, GOAL_PATROL, GoalAction::NewPatrol, (patrol, last), &mut EeUnitsGoalIo::default());
        goal
    }
}
