//! Live aircraft interactions. Each goal, path, animation or traffic call runs
//! after any unit and class reads that supply its arguments have finished.
use super::*;
use crate::ids::AtcId;
use crate::units::cu_records::{FloatField, RecordQuery};

use crate::units::host_fwd::p;
use crate::units::rust_goal::*;
use crate::units::uu::UuHost;
use crate::units::uu_host::Game as WorldUnits;
use crate::units::{atc, goal_calls, goal_obj, host_fwd, rec, uc_view, ucn_noted};

pub(super) fn goal_kind_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> u8 {
    if goal == 0 {
        0
    } else {
        owner.inspect(|w| goal_obj::goal_kind_at_in(w, goal as usize))
    }
}

pub(super) fn patrol_target_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> u64 {
    goal_obj::invoke_in(owner, goal, crate::units::rust_goal::GoalAction::PatrolTarget, (0, 0)) as u64
}

pub(super) fn location_point_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> [f32; 3] {
    let pt = goal_calls::goal_location_point_any_for(owner, goal);
    [pt.x, pt.y, pt.z]
}

pub(super) fn explore_center_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> [f32; 3] {
    let mut target = [0.; 3];
    goal_calls::goal_explore_center_in(owner, crate::units::rust_goal::GoalAction::ExploreTile, goal, &mut target);
    [target[0], target[1], 0.]
}

pub(super) fn step_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64, unit: u64) {
    goal_obj::invoke_in(owner, goal, crate::units::rust_goal::GoalAction::Step, (unit, 0));
}

pub(super) fn goal_location_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> [f32; 3] {
    let mut io = EeUnitsGoalIo::default();
    goal_obj::invoke_io_in(owner, goal, crate::units::rust_goal::GoalAction::Location, (0, 0), &mut io);
    [io.f[0], io.f[1], io.f[2]]
}

pub(super) fn destination_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    unit: u64,
    goal: u64,
    target: &mut [f32; 3],
) {
    let mut io = EeUnitsGoalIo::default();
    io.f[..3].copy_from_slice(target);
    goal_obj::invoke_io_in(owner, goal, crate::units::rust_goal::GoalAction::Destination, (unit, 0), &mut io);
    target.copy_from_slice(&io.f[..3]);
}

pub(super) fn set_attack_target_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64, enemy: u64) {
    goal_obj::invoke_in(owner, goal, crate::units::rust_goal::GoalAction::SetTarget, (enemy, 0));
}

pub(super) fn goal_flag_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> bool {
    owner.inspect(|w| goal_obj::goal_b1c_in(w, goal))
}

pub(super) fn new_location_in(owner: &dyn crate::world::game_hooks::GameWorld, target: [f32; 3], flag: bool) -> u64 {
    goal_calls::goal_new_location_in(
        owner,
        flag,
        crate::units::location::EeUnitsLocationGoal { location: target, forced_move: true, ..Default::default() },
    )
}

pub(super) fn set_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, goal: u64) {
    crate::units::goals::unit_set_goal_in(owner, unit, crate::units::goals::QueueEntry { index: 0, goal }, false);
}

pub(super) fn goal_action_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> i32 {
    goal_obj::invoke_in(owner, goal, crate::units::rust_goal::GoalAction::StartAction, (0, 0)) as i32
}

pub(super) fn attack_ground_goal_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    target: [f32; 3],
    flag: bool,
) -> u64 {
    goal_calls::attack_ground_in(owner, flag, target)
}

impl UcaRust for crate::units::uc_body::game::Game {
    fn goal(&mut self, unit: u64) -> u64 {
        crate::units::uc_body::UcHost::current_goal(self, unit)
    }
    fn goal_kind(&mut self, goal: u64) -> u8 {
        goal_kind_in(&crate::astar::world_view::RegisteredWorld, goal)
    }
    fn patrol_tile(&mut self, goal: u64) -> [i32; 2] {
        let target = patrol_target_in(&crate::astar::world_view::RegisteredWorld, goal);
        self.tile_xy(target)
    }
    fn location_point(&mut self, goal: u64) -> [f32; 3] {
        location_point_in(&crate::astar::world_view::RegisteredWorld, goal)
    }
    fn explore_center(&mut self, goal: u64) -> [f32; 3] {
        explore_center_in(&crate::astar::world_view::RegisteredWorld, goal)
    }
    fn start_action(&mut self, unit: u64, action: i32) {
        crate::units::cu_body::start_action(&mut crate::units::cu_body::game::Game::default(), unit, i64::from(action));
    }
    fn step_goal(&mut self, goal: u64, unit: u64) {
        step_goal_in(&crate::astar::world_view::RegisteredWorld, goal, unit);
    }
    fn traffic_type(&mut self, unit: u64) -> i32 {
        rec::with_unit_class(unit, |_, c| c.fields.mAirTrafficType).unwrap_or_default()
    }
    fn ground_target(&mut self, goal: u64) -> [f32; 3] {
        let pt = crate::combat::goal_objects::ee_combat_ground_target_point(goal);
        [pt.x, pt.y, pt.z]
    }
    fn goal_location(&mut self, goal: u64) -> [f32; 3] {
        goal_location_in(&crate::astar::world_view::RegisteredWorld, goal)
    }
    fn destination(&mut self, unit: u64, goal: u64, target: &mut [f32; 3]) {
        destination_in(&crate::astar::world_view::RegisteredWorld, unit, goal, target);
    }
    fn attack_target(&mut self, goal: u64) -> u64 {
        crate::combat::goal_attack::attack_of(goal).target
    }
    fn complex(&mut self, unit: u64) -> u64 {
        rec::complex_handle(unit)
    }
    fn has_projectile(&mut self, unit: u64) -> bool {
        rec::with_unit_class(unit, |_, c| c.links.mProjectileClass.is_some()).unwrap_or(false)
    }
    fn drop_location(&mut self, unit: u64, target: &mut [f32; 3]) -> u64 {
        crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, 0, target)
    }
    fn location(&mut self, unit: u64) -> [f32; 3] {
        host_fwd::unit_location(unit)
    }
    fn footprint(&mut self, unit: u64) -> ([i32; 2], i32) {
        rec::with_unit_and_class(unit, |_, u, c| ([u.rts.mTileX, u.rts.mTileY], c.map_or(0, |c| c.fields.mTileSize)))
            .unwrap_or_default()
    }
    fn tile_xy(&mut self, unit: u64) -> [i32; 2] {
        crate::units::uc_body::UcHost::tile_coords(self, unit)
    }
    fn cruise(&mut self, class: u64) -> f32 {
        rec::with_class(class, |c| c.unit_class().fields.mCruiseAltitude).unwrap_or_default()
    }
    fn landing_point(&mut self, unit: u64, target: &mut [f32; 3]) {
        crate::units::landing::find_landing_point_in(&crate::astar::world_view::RegisteredWorld, unit, target);
    }
    fn map_tile(&mut self, xy: [i32; 2]) -> u64 {
        crate::units::uc_body::UcHost::tile_at(self, xy)
    }
    fn closest_tile(&mut self, at: [f32; 3]) -> u64 {
        crate::terrain::ground::closest_tile(at).0
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        WorldUnits.tile_height(tile)
    }
    fn approach_carrier(&mut self, class: u64, unit: u64, steep: bool) {
        ucn_noted::ee_units_ucn_approach_carrier(class, unit, steep);
    }
    fn traffic(&mut self, unit: u64) -> Option<AtcId> {
        crate::world::RecordRead::scope(|t| uc_view::air_traffic(&rec::unit_view(t, unit)?))
    }
    fn remove_plane(&mut self, control: Option<AtcId>, unit: u64) {
        if let Some(id) = control {
            let base = self.home(unit);
            atc::host_remove_plane(id, p(base), p(unit));
        }
    }
    fn load_at_home(&mut self, unit: u64) {
        let base = self.home(unit);
        crate::units::cu_cargo::load_cargo(&mut crate::units::cu_body::game::Game::default(), base, unit, true, false);
    }
    fn set_home(&mut self, unit: u64, airport: u64) {
        crate::units::cu_world::set_home_base(&mut crate::units::cu_body::game::Game::default(), unit, airport);
    }
    fn take_off_carrier(&mut self, class: u64, unit: u64) {
        ucn_noted::ee_units_ucn_take_off_from_carrier(class, unit);
    }
    fn nearest_airport(&mut self, control: Option<AtcId>, unit: u64) -> u64 {
        control.map_or(0, |id| atc::host_find_nearest_airport(id, p(unit)) as u64)
    }
    fn home(&mut self, unit: u64) -> u64 {
        crate::world::RecordRead::scope(|t| rec::unit_view(t, unit).map_or(0, |u| u.home_base_handle()))
    }
    fn home_facing(&mut self, unit: u64) -> u32 {
        let base = self.home(unit);
        rec::with_unit(base, |b| b.complex.mFacing).unwrap_or_default()
    }
    fn approach_runway(&mut self, class: u64, unit: u64, dir: (i32, i32)) {
        ucn_noted::ee_units_ucn_approach_runway(class, unit, dir.0, dir.1);
    }
    fn targets_enemies(&mut self, unit: u64) -> bool {
        let behavior = rec::with_unit(unit, |u| u.complex.mBehavior).flatten();
        crate::world::unit_fields::behavior_fields(behavior).is_some_and(|b| b.mCanTargetEnemies)
    }
    fn nearby_target(&mut self, unit: u64, tile: [i32; 2], radius: f32) -> u64 {
        crate::units::uu_body::find_target_near(&mut crate::units::uu_body::game::host(), unit, tile, radius)
    }
    fn set_attack_target(&mut self, goal: u64, enemy: u64) {
        set_attack_target_in(&crate::astar::world_view::RegisteredWorld, goal, enemy);
    }
    fn clear_goals(&mut self, unit: u64) {
        crate::units::cu_life::clear_goals(&mut crate::units::cu_body::game::Game::default(), unit, 0);
    }
    fn goal_flag(&mut self, goal: u64) -> bool {
        goal_flag_in(&crate::astar::world_view::RegisteredWorld, goal)
    }
    fn new_location(&mut self, target: [f32; 3], flag: bool) -> u64 {
        new_location_in(&crate::astar::world_view::RegisteredWorld, target, flag)
    }
    fn set_goal(&mut self, unit: u64, goal: u64) {
        set_goal_in(&crate::astar::world_view::RegisteredWorld, unit, goal);
    }
    fn goal_action(&mut self, goal: u64) -> i32 {
        goal_action_in(&crate::astar::world_view::RegisteredWorld, goal)
    }
    fn action_changed(&mut self, class: u64, unit: u64) {
        crate::units::uck_kinds::game::action_changed(class, unit);
    }
    fn airport_slot(&mut self, control: Option<AtcId>, index: u32, unit: u64) -> Option<(u64, u64)> {
        let id = control?;
        crate::units::player_units::UnitQuery::Unit(unit)
            .read(|world, aircraft| atc::airport_slot(world, id, index, aircraft))?
    }
    fn kill(&mut self, unit: u64) {
        crate::units::cu_body::kill(&mut crate::units::cu_body::game::Game::default(), unit, true, false, false);
    }
    fn return_to_airport(&mut self, class: u64, unit: u64) {
        ucn_noted::ee_units_ucn_return_to_airport(class, unit);
    }
    fn take_off_runway(&mut self, class: u64, unit: u64, dir: (i32, i32)) {
        ucn_noted::ee_units_ucn_take_off_from_runway(class, unit, dir.0, dir.1);
    }
    fn refuel(&mut self, unit: u64, class: u64) {
        self.edit_unit(unit, UnitEdit::Refuel(class));
    }
    fn takeoff_animation(&mut self, unit: u64) {
        crate::units::cu_body::set_animation(&mut crate::units::cu_body::game::Game::default(), unit, 0xd, -1, false);
    }
    fn waypoint(&mut self, unit: u64) -> Option<[f32; 3]> {
        crate::units::waypoints::with_list(unit, |l| l.path_start()).flatten().map(|(p, _)| p)
    }
    fn height_at(&mut self, class: u64, unit: u64, point: [f32; 3]) -> f32 {
        ucn_noted::ee_units_ucn_height_at(class, unit, point[0], point[1], point[2])
    }
    fn queue_landing(&mut self, control: Option<AtcId>, unit: u64) -> i32 {
        control.map_or(0, |id| atc::host_queue_request(id, p(self.home(unit)), p(unit), 1))
    }
    fn attack_ground(&mut self, unit: u64, target: [f32; 3], flag: bool) {
        let goal = attack_ground_goal_in(&crate::astar::world_view::RegisteredWorld, target, flag);
        self.set_goal(unit, goal);
    }
    fn velocity(&mut self, unit: u64) -> f32 {
        rec::with_unit(unit, |u| u.complex.mVelocity).unwrap_or_default()
    }
    fn range(&mut self, unit: u64) -> f32 {
        FloatField::Range.live(unit)
    }
    fn hit_distance_squared(&mut self, unit: u64, enemy: u64) -> f32 {
        crate::combat::cg_query::cgq_hit_distance_squared(unit, enemy, -10000., -10000.)
    }
    fn add_weight(&mut self, unit: u64) {
        if let Some(id) = self.traffic(unit) {
            atc::host_add_cargo_weight(id, p(unit));
        }
    }
    fn transform(&mut self, unit: u64) -> GeTransformation {
        rec::with_unit(unit, |u| u.physical_model.location).unwrap_or(GeTransformation::IDENTITY)
    }
    fn bomb_offset(&mut self, unit: u64) -> [f32; 3] {
        let model = host_fwd::unit_model_state(unit);
        let resources = &model.assets;
        let part = resources.graphics.part(model.handle, model.animation, crate::geom::graphic::Tags::Weapon);
        if part.tag_count.is_none() || part.points.is_empty() {
            return [0., 0., 0.5];
        }
        let (index, frame) =
            rec::with_unit(unit, |u| (u.complex.mWeaponTagPoint as usize, u.physical_model.frame)).unwrap_or_default();
        let pt = part.points.get(index).map(|&tag| resources.models.tag_chain(tag, frame).offset()).unwrap_or_default();
        [pt.x, pt.y, pt.z]
    }
    fn bomb_parameters(&mut self, class: u64, unit: u64) -> [f32; 3] {
        crate::units::player_units::UnitQuery::Unit(unit)
            .read(|w, u| {
                let projectile = w.unit_classes().by_handle(class).and_then(|c| w.class(c.links.mProjectileClass?));
                let stats =
                    w.units().get_by_handle(u).and_then(|u| w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)));
                [
                    projectile.map_or(0., |c| c.fields.mAcceleration),
                    stats.map_or(0., |s| s.fields.mLaunchSpeed),
                    stats.map_or(0., |s| s.fields.mScale),
                ]
            })
            .unwrap_or_default()
    }
    fn area_effect(&mut self, unit: u64) -> f32 {
        FloatField::AreaEffect.live(unit)
    }
    fn ammunition(&mut self, unit: u64) -> u32 {
        rec::with_unit(unit, |u| u.complex.mAmmunition).unwrap_or_default()
    }
    fn drop_path(&mut self, unit: u64) {
        crate::units::waypoints::ee_units_waypoints_drop(unit);
    }
    fn ground_under(&mut self, unit: u64) -> f32 {
        rec::TileSource::Unit(unit).read(|tile| tile.height()).unwrap_or_default()
    }
    fn physics_model(&self, class: u64) -> Option<i32> {
        let model = crate::units::uc_host_fwd::class_links(class)?.mPhysicsModel;
        crate::units::uc_view::physics_model_kind(model.raw())
    }
    fn angular_velocity(&self, unit: u64) -> GeOrientation {
        crate::units::rec::with_unit(unit, |u| u.complex.mAngularVelocity).unwrap_or_default()
    }
    fn compute_roll(&mut self, model: i32, unit: u64, yaw: f32) -> f32 {
        crate::units::pm::ee_units_pm_compute_roll(model, crate::units::host_fwd::p(unit), yaw)
    }
    fn path_toward(&mut self, unit: u64, from: [f32; 3], to: [f32; 3], snap: bool) {
        crate::units::cls_move_host::ee_units_mv_path_toward(
            unit,
            from[0],
            from[1],
            from[2],
            to[0],
            to[1],
            to[2],
            u8::from(snap),
        );
    }
    fn add_waypoint_at(&mut self, unit: u64, p: [f32; 3], snap: bool) {
        crate::units::cls_move_host::ee_units_mv_add_waypoint_at(unit, p[0], p[1], p[2], u8::from(snap));
    }
    fn aim_point(&mut self, unit: u64, target: [f32; 3]) -> [f32; 3] {
        crate::units::uu_ffi::aim_point(unit, target)
    }
}
