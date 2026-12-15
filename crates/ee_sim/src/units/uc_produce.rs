//! `EEUnitClass::ProduceUnit` over its C++ statements (the units' lane, round 6; was EEUnitClass.cpp): the
//! population check, an aircraft or projectile loaded into its producer (or the air traffic's cargo), any other
//! unit placed by the producer (a ship at its dock, by its queued goal's point), its yaw aligned, its cloak, and
//! the producer's queued goals handed on (clones, build targets, garrisons, a location moved onto standable
//! ground, a citizen's attack turned into gathering), the creation sound and effect.
use crate::units::uc_body::*;

const UNIT_TYPE_CP_MISSILE_BASE: u32 = 0x2ed;
const UNIT_TYPE_AIRPORT: i64 = 0x42;
const UNIT_TYPE_NAVY_YARD: u32 = 0x41;
const CATEGORY_MISSILE: i64 = 0xc;
const CATEGORY_PROJECTILE: i64 = 9;
#[cfg(not(test))]
const CATEGORY_LAND_CITIZEN: i64 = 6;
#[cfg(not(test))]
const CATEGORY_NAVAL_CITIZEN: i64 = 0x16;
const FAMILY_HELICOPTER: i64 = 0x10;
const MOVEMENT_SEA: i64 = 4;
const MOVEMENT_SPACE: i64 = 8;
const GOAL_LOCATION: u8 = crate::unit_ids::EEUnitGoalKind::kGoalLocation as u8;
const GOAL_ATTACK_UNIT: u8 = crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8;
const GOAL_BUILD_REPAIR: u8 = crate::unit_ids::EEUnitGoalKind::kGoalBuildRepair as u8;
const GOAL_LOAD_GARRISON: u8 = crate::unit_ids::EEUnitGoalKind::kGoalLoadGarrison as u8;
/// `k447AFC` (the location's rings per outer sphere)
const RINGS_PER_SPHERE: f32 = 10.0;

/// `ee_units_uu_find_placement`'s arguments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FindPlacement {
    pub point: [f32; 3],
    pub unit: u64,
    pub class: u64,
    pub x: u32,
    pub y: u32,
    pub size: i32,
    pub rings: i32,
    pub flags: [bool; 4],
    pub target: u64,
}

/// The unit utilities' Rust the body calls (their FFI functions, as the C++ called them).
pub trait UcRust: UcHost {
    fn find_placement(&mut self, p: &FindPlacement, m: &mut [[f32; 4]; 4]) -> bool;
    fn dock_ship_placement(
        &mut self,
        point: [f32; 3],
        class: u64,
        unit: u64,
        face: bool,
        facing_only: bool,
        m: &mut [[f32; 4]; 4],
    ) -> bool;
    fn can_stand_on(&mut self, x: i32, y: i32, unit: u64) -> bool;
}

fn identity() -> [[f32; 4]; 4] {
    let mut m = [[0.0; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    m
}

/// `UMFloor` (cu_body.rs's)
fn floor(value: f32) -> i32 {
    let rounded = ee_base::math::um::lrintf(value);
    if rounded as f32 > value {
        rounded.wrapping_sub(1)
    } else {
        rounded
    }
}

#[derive(Default)]
pub struct TrafficLoad {
    pub control: Option<crate::ids::AtcId>,
    pub used: i32,
    pub capacity: i32,
}

impl TrafficLoad {
    fn read(world: &crate::World, producer: u64, traffic: i32) -> Self {
        let control = world
            .units()
            .get_by_handle(producer)
            .and_then(|unit| crate::units::atc::controller(world, unit, i64::from(traffic)));
        let load = control.and_then(|id| world.atcs().get(id));
        Self { control, used: load.map_or(0, |a| a.used_cargo), capacity: load.map_or(0, |a| a.max_cargo) }
    }
}

pub trait Production: UcRust {
    fn create_for_producer(&mut self, unit: u64, class: u64, m: [[f32; 4]; 4]) -> u64;
    fn align_yaw(&mut self, unit: u64, placement: [[f32; 4]; 4], adjusted: &mut [[f32; 4]; 4]);
    fn container_of(&mut self, unit: u64) -> u64;
    fn flies_over(&mut self, class: u64) -> bool;
    fn cloak_at_spawn(&mut self, created: u64);
    fn creation_sound(&mut self, producer: u64, created: u64);
    fn inherit_build_target(&mut self, created: u64, goal: u64);
    fn can_garrison(&mut self, created: u64) -> bool;
    fn load_container(&mut self, goal: u64) -> u64;
    fn add_to_load(&mut self, container: u64, created: u64);
    fn add_created(&mut self, goal: u64, created: u64);
    fn copy_order(&mut self, queued: u64, created: u64) -> u64 {
        let goal = self.clone_goal(queued);
        if matches!(self.goal_type(goal), 7 | 12) {
            self.add_created(goal, created);
        }
        goal
    }
    fn collision_sphere(&mut self, unit: u64) -> f32;
    fn is_citizen(&mut self, unit: u64) -> bool;
    fn gather_instead(&mut self, created: u64, attack: u64) -> Option<u64>;
    fn goal_action(&mut self, goal: u64) -> u32;
    fn production_population(&mut self, unit: u64) -> i32;
    fn is_aircraft(&mut self, class: u64) -> bool;
    fn traffic_load(&mut self, unit: u64, traffic: i32) -> TrafficLoad;
    fn free_weight(&mut self, unit: u64, control: Option<crate::ids::AtcId>) -> i32;
    fn transport_capacity(&mut self, unit: u64) -> i32;
    fn load_aircraft(&mut self, unit: u64, created: u64);
    fn create_carrier_aircraft(&mut self, carrier: u64);
    /// The recorded line goes from the created unit to the goal, including both ends.
    fn production_line(&mut self, created: u64, to: [i32; 2]) -> Vec<(i32, i32)>;
    fn set_goal_location(&mut self, goal: u64, [x, y, z]: [f32; 3]) {
        crate::units::goal_calls::ee_units_location_goal_set_point(goal, x, y, z);
    }
}
/// `ProduceUnit(unit, made, arg)` of class `class`: whether `made` was produced (see the module).
pub fn produce_unit<H: Production + ?Sized>(h: &mut H, class: u64, unit: u64, made: u64, arg: bool) -> bool {
    let mut placement = identity();
    let mut adjusted = identity();
    let mut goal_point = [0.0f32; 3];
    let mut goal_position = [0.0f32; 3];
    let mut created: u64 = 0;
    let mut queue: usize = 1;
    let mut loaded = false;
    let mut success = true;
    let mut have_goal_point = false;
    // GetExtraPopulation grants one slot for every type.
    let limit = h.population_limit(unit).wrapping_add(1);
    let needed = h.production_population(unit).wrapping_add(h.class_profile(made).weight);
    if needed > limit {
        return false;
    }
    let category = h.class_profile(made).category;
    let aircraft = (h.unit_type_id(unit) == UNIT_TYPE_CP_MISSILE_BASE && category == CATEGORY_MISSILE)
        || h.is_aircraft(made)
        || category == CATEGORY_PROJECTILE;
    if aircraft {
        let aircraft = h.class_profile(made);
        let traffic = aircraft.traffic;
        let can_load = if traffic != 0 {
            let TrafficLoad { control, used, capacity } = h.traffic_load(unit, traffic);
            used.wrapping_add(aircraft.weight) <= capacity && h.free_weight(unit, control) >= aircraft.weight
        } else {
            let capacity = h.transport_capacity(unit);
            let weight = aircraft.weight;
            weight.wrapping_sub(h.cargo_room(unit)).wrapping_add(capacity) <= capacity
        };
        if can_load {
            placement[0][3] = -10000.0;
            placement[1][3] = -10000.0;
            created = h.create_for_producer(unit, made, placement);
            h.load_aircraft(unit, created);
            loaded = true;
            if h.paratrooper_bomber(created) {
                h.create_carrier_aircraft(created);
            }
        } else {
            success = false;
        }
    } else {
        queue = if h.class_profile(made).family == FAMILY_HELICOPTER && h.unit_type_id(unit) != UNIT_TYPE_NAVY_YARD {
            2
        } else {
            1
        };
        let rings = if !h.human_owner(unit) { 5 } else { 1 };
        let queued = h.first_queued_goal(unit, queue);
        if queued != 0 {
            if h.class_profile(class).unit_type != UNIT_TYPE_AIRPORT {
                let goal = h.first_queued_goal(unit, queue);
                h.read_goal_location(goal, &mut goal_point);
                have_goal_point = true;
            } else {
                let goal = h.first_queued_goal(unit, queue);
                if h.goal_type(goal) != GOAL_ATTACK_UNIT {
                    // the original does not set the flag on this branch
                    h.read_goal_location(goal, &mut goal_point);
                } else {
                    let target = h.attack_unit_target(goal);
                    if target == 0 {
                        have_goal_point = false;
                    } else {
                        let complex = h.complex_handle(target);
                        let container = if complex != 0 { h.container_of(complex) } else { 0 };
                        goal_point = h.world_position(if container != 0 { container } else { target });
                        have_goal_point = true;
                    }
                }
            }
        }
        let domains = i64::from(h.class_profile(made).domains);
        let placed = if domains & MOVEMENT_SEA != 0 {
            h.dock_ship_placement(goal_point, made, unit, have_goal_point, true, &mut placement)
        } else if domains & MOVEMENT_SPACE != 0 {
            h.dock_ship_placement(goal_point, made, unit, have_goal_point, false, &mut placement)
        } else {
            let [x, y] = h.tile_coords(unit).map(|v| v as u32);
            let find = FindPlacement {
                point: goal_point,
                unit: 0,
                class: made,
                x,
                y,
                size: h.class_profile(class).tile_size,
                rings,
                flags: [!h.human_owner(unit), false, have_goal_point, false],
                target: unit,
            };
            h.find_placement(&find, &mut placement)
        };
        if !placed {
            success = false;
        } else {
            created = h.create_for_producer(unit, made, placement);
            if i64::from(h.class_profile(made).domains) & MOVEMENT_SEA != 0 {
                h.align_yaw(created, placement, &mut adjusted);
            }
            if h.flies_over(made) {
                h.align_yaw(created, placement, &mut adjusted);
            }
            h.cloak_at_spawn(created);
        }
    }
    if created == 0 {
        return false;
    }
    if !loaded && h.first_queued_goal(unit, queue) != 0 {
        h.clear_goal_queue(created);
        // Earlier callbacks can change the producer's queue. Read one order at a time.
        let mut i = 0;
        while let Some(queued) = h.queued_goal_at(unit, queue, i) {
            i += 1;
            let mut goal: u64;
            if h.goal_suits(queued, created) {
                let kind = h.goal_type(queued);
                if kind == GOAL_BUILD_REPAIR {
                    h.inherit_build_target(created, queued);
                    continue;
                } else if kind == GOAL_LOAD_GARRISON {
                    if h.can_garrison(created) {
                        goal = h.copy_order(queued, created);
                        let container = h.load_container(queued);
                        h.add_to_load(container, created);
                    } else {
                        let container = h.load_container(queued);
                        if container == 0 {
                            continue;
                        }
                        goal_position = h.world_position(container);
                        goal = h.new_location(goal_position);
                    }
                } else {
                    goal = h.copy_order(queued, created);
                }
            } else {
                h.read_goal_location(queued, &mut goal_position);
                goal = h.new_location(goal_position);
            }
            if goal == 0 {
                continue;
            }
            if h.goal_type(goal) == GOAL_LOCATION {
                h.read_goal_location(goal, &mut goal_position);
                let line = h.production_line(created, [floor(goal_position[0]), floor(goal_position[1])]);
                if let Some((x, y)) = line.into_iter().rev().find(|&(x, y)| h.can_stand_on(x, y, created)) {
                    let sphere = h.collision_sphere(created);
                    let rings = ee_base::math::um::lrintf(sphere * RINGS_PER_SPHERE);
                    let find = FindPlacement {
                        point: h.physical_position(unit),
                        unit: created,
                        class: 0,
                        x: x as u32,
                        y: y as u32,
                        size: 1,
                        rings,
                        flags: [true, true, true, false],
                        target: 0,
                    };
                    if h.find_placement(&find, &mut adjusted) {
                        let at = [adjusted[0][3], adjusted[1][3], adjusted[2][3]];
                        h.set_goal_location(goal, at);
                    }
                }
            }
            if h.goal_type(goal) == GOAL_ATTACK_UNIT && h.is_citizen(created) {
                if let Some(gather) = h.gather_instead(created, goal) {
                    goal = gather;
                    h.edit_unit(created, UnitEdit::GatherBehavior);
                }
            }
            h.queue_goal(created, goal);
        }
        let current = h.current_goal(created);
        if current != 0 {
            let action = h.goal_action(current);
            h.start_unit_action(created, action);
            h.unit_action_changed(created);
        }
    }
    h.creation_sound(unit, created);
    if arg {
        h.stop_unit_effect(unit);
    }
    success
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::units::uc_body::game::Game;

    use crate::units::{atc, rec};
    use crate::units::{goal_obj, rust_goal::GoalAction};
    impl Production for Game {
        fn create_for_producer(&mut self, unit: u64, class: u64, m: [[f32; 4]; 4]) -> u64 {
            self.spawn_owner(unit).map_or(0, |id| self.spawn_at(class, Some(unit), m, id as i32))
        }
        fn align_yaw(&mut self, unit: u64, placement: [[f32; 4]; 4], adjusted: &mut [[f32; 4]; 4]) {
            use ee_base::math::{transform::RotationOrder, types::GeTransformation};
            let Some(mut adj) = rec::with_unit(unit, |u| u.physical_model.location) else { return };
            let yaw = GeTransformation { m: placement }.orientation().yaw;
            adj.set_orientation(RotationOrder::Ypr, yaw, 0., 0.);
            *adjusted = adj.m;
            self.apply_transform(unit, adjusted);
        }
        fn container_of(&mut self, unit: u64) -> u64 {
            use crate::units::cu_records::RecordQuery;
            crate::units::cu_records::Query::Container.live(unit) as u64
        }
        fn flies_over(&mut self, class: u64) -> bool {
            crate::units::cls_dispatch::class_flies_over(class)
        }
        fn cloak_at_spawn(&mut self, created: u64) {
            let check = crate::units::unit_geom::geometry_for(
                &crate::astar::world_view::RegisteredWorld,
                created,
                |world, unit| {
                    let (x, y) = unit.tile_xy();
                    let player = unit.player_in(world).map_or(0, |p| p.id());
                    Some(world.shared.areas.spawn_cloak_in(
                        world,
                        created,
                        player,
                        ee_base::math::types::Ge2DPoint { x: x as f32, y: y as f32 },
                    ))
                },
            );
            if check.is_some_and(|check| check.covered()) {
                crate::units::player_rest::game::CloakChange::Cloakable(true).apply(created);
            }
        }
        fn creation_sound(&mut self, producer: u64, created: u64) {
            use crate::units::audio::{self, Playback};
            use crate::units::cu_records::RecordQuery;
            #[derive(Clone, Copy)]
            struct LocalCreation(u64);
            impl RecordQuery for LocalCreation {
                type Value = Option<audio::Cue>;
                fn resolve(self, world: &crate::World, producer: u64) -> Self::Value {
                    let local = crate::units::cu_view::LocalOwnership.resolve(world, producer);
                    (local.owner == local.viewer.unwrap_or_default())
                        .then(|| audio::UnitCue::Creation.resolve(world, self.0))
                }
            }
            if let Some(cue) = LocalCreation(created).live(producer).filter(|cue| cue.handle != 0) {
                cue.play(Playback::DefaultVolume);
            }
        }
        fn inherit_build_target(&mut self, created: u64, goal: u64) {
            let target =
                goal_obj::invoke_in(&crate::astar::world_view::RegisteredWorld, goal, GoalAction::BuildFields, (0, 0));
            crate::units::cu_cargo::add_build_target(
                &mut crate::units::cu_body::game::Game::default(),
                created,
                target as u64,
            );
        }
        fn can_garrison(&mut self, created: u64) -> bool {
            rec::with_unit_class(created, |_, c| c.fields.mCanGarrison).unwrap_or_default()
        }
        fn load_container(&mut self, goal: u64) -> u64 {
            let goal = if self.goal_type(goal) == GOAL_LOAD_GARRISON { goal } else { 0 };
            goal_obj::invoke_in(&crate::astar::world_view::RegisteredWorld, goal, GoalAction::LoadFields, (0, 0)) as u64
        }
        fn add_to_load(&mut self, container: u64, created: u64) {
            let active = rec::with_unit(container, |u| u.complex.mActiveGoal).flatten();
            if let Some(active) = active {
                let raw = active.to_raw();
                if self.goal_type(raw) == GOAL_LOAD_GARRISON {
                    goal_obj::invoke_in(
                        &crate::astar::world_view::RegisteredWorld,
                        raw,
                        GoalAction::LoadAddUnit,
                        (created, 0),
                    );
                }
            }
        }
        fn add_created(&mut self, goal: u64, created: u64) {
            goal_obj::invoke_in(
                &crate::astar::world_view::RegisteredWorld,
                goal,
                GoalAction::AddCreatedUnit,
                (created, 0),
            );
        }
        fn collision_sphere(&mut self, unit: u64) -> f32 {
            rec::with_unit_class(unit, |_, c| c.fields.mOuterCollisionSphere).unwrap_or_default()
        }
        fn is_citizen(&mut self, unit: u64) -> bool {
            rec::with_unit_class(unit, |_, c| {
                matches!(i64::from(c.fields.mCategory), CATEGORY_LAND_CITIZEN | CATEGORY_NAVAL_CITIZEN)
            })
            .unwrap_or_default()
        }
        fn gather_instead(&mut self, created: u64, attack: u64) -> Option<u64> {
            let target = self.attack_unit_target(attack);
            let tile = rec::with_unit(target, |u| (i64::from(u.rts.mTileX), i64::from(u.rts.mTileY)))?;
            if !crate::units::eu_body::game::run_can_gather((created, target), tile, (false, true)) {
                return None;
            }
            let owner = &crate::astar::world_view::RegisteredWorld;
            let gather = crate::units::goal_calls::gather_in(owner, true, target, 0);
            goal_obj::delete_goal_in(owner, attack);
            Some(gather)
        }
        fn goal_action(&mut self, goal: u64) -> u32 {
            goal_obj::invoke_in(&crate::astar::world_view::RegisteredWorld, goal, GoalAction::StartAction, (0, 0))
                as u32
        }
        fn production_population(&mut self, unit: u64) -> i32 {
            let player = crate::units::unit_queries::UnitQueries { unit, class: 0 }
                .inspect_target(|t| rec::player_handle_in(t.world, t.unit().and_then(|u| u.rts.mPlayer)));
            crate::cp::player_world::total_population(player, true, false) as i32
        }
        fn is_aircraft(&mut self, class: u64) -> bool {
            crate::units::cu_fwd_view::is_aircraft(class) != 0
        }
        fn traffic_load(&mut self, unit: u64, traffic: i32) -> TrafficLoad {
            crate::units::player_units::UnitQuery::Unit(unit)
                .read(|world, producer| TrafficLoad::read(world, producer, traffic))
                .unwrap_or_default()
        }
        fn free_weight(&mut self, unit: u64, control: Option<crate::ids::AtcId>) -> i32 {
            control
                .map_or(0, |id| atc::host_free_cargo_weight(id, std::ptr::with_exposed_provenance_mut(unit as usize)))
        }
        fn transport_capacity(&mut self, unit: u64) -> i32 {
            rec::with_unit_class(unit, |_, c| c.fields.mTransportCapacity).unwrap_or_default()
        }
        fn load_aircraft(&mut self, unit: u64, created: u64) {
            crate::units::cu_cargo::load_cargo(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                created,
                true,
                false,
            );
        }
        fn create_carrier_aircraft(&mut self, carrier: u64) {
            crate::units::uca_air::carrier_aircraft(self, carrier, -1);
        }
        fn production_line(&mut self, created: u64, [x, y]: [i32; 2]) -> Vec<(i32, i32)> {
            let (from, capture) = crate::units::uu_cases::read_records(|view| {
                let from = rec::unit_in(view.0, created).map_or([0; 2], |u| [u.rts.mTileX, u.rts.mTileY]);
                (from, crate::units::uu_line::CombatCapture::new(&view.0.shared.recording))
            });
            crate::units::uu_line::tile_line_recorded(
                &mut crate::units::uu_line::game_host(),
                &capture,
                from,
                [x, y],
                true,
                true,
            )
        }
    }
    impl UcRust for Game {
        fn find_placement(&mut self, p: &FindPlacement, m: &mut [[f32; 4]; 4]) -> bool {
            crate::units::uu_ffi::find_placement_of(p, m)
        }
        fn dock_ship_placement(
            &mut self,
            point: [f32; 3],
            class: u64,
            unit: u64,
            face: bool,
            facing_only: bool,
            m: &mut [[f32; 4]; 4],
        ) -> bool {
            crate::units::uu_ffi::dock_ship_placement(point, class, unit, face, facing_only, m)
        }
        fn can_stand_on(&mut self, x: i32, y: i32, unit: u64) -> bool {
            crate::units::uu_ffi::ee_units_uu_can_stand_on(x, y, unit) != 0
        }
    }
}

#[cfg(test)]
#[path = "uc_produce_tests.rs"]
mod tests;
