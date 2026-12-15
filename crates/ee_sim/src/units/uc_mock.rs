//! Test double for unit-class behavior. Records typed changes, creation events and model queries.

use crate::combat::captured::FormulaTrace;
use crate::units::uc_anim::UcRegions;
use crate::units::uc_body::{TickCall, UcHost, UnitEdit};
use crate::units::uc_create::{CreationEvent, Placement, UcCreateRust};
use crate::units::uc_produce::{FindPlacement, UcRust};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Mock {
    pub launch_tags: Vec<u64>,
    pub pitch_maps: Vec<u64>,
    pub roll_maps: Vec<u64>,
    pub wall: bool,
    pub computer: bool,
    pub flying: Option<f32>,
    pub launches: Vec<(usize, u64, u64, [f32; 3])>,
    pub next_parts: BTreeMap<u64, u64>,
    pub previous_parts: BTreeMap<u64, u64>,
    pub group_inverse: Option<f32>,
    pub assigned: Vec<(u64, u64)>,
    pub owners: Vec<(u64, u64)>,
    pub attacks: Vec<[f32; 3]>,
    pub sound_params: [f32; 3],
    pub spawn_tiles: Vec<(u64, u64, [i32; 2], i32)>,
    pub spawn_points: Vec<(u64, u64, [[f32; 4]; 4], i32)>,
    pub path_drops: Vec<(u64, usize, usize)>,
    pub in_cinematic: bool,
    pub on_map: bool,
    pub visible_to_current: bool,
    pub seen_reads: Vec<(usize, u64)>,
    /// Unit, edit count before placement, and resulting requested translation.
    pub tile_updates: Vec<(u64, usize, [f32; 3])>,
    pub frame: u32,
    pub rot_time: i32,
    pub ticks: Vec<TickCall>,
    pub foundation_reads: Vec<u64>,
    pub timers_at: usize,
    pub life: std::collections::VecDeque<bool>,
    pub life_reads: Vec<u64>,
    pub production: i32,
    pub instant: bool,
    pub number: u32,
    pub animation_time: u32,
    pub fires_over_walls: bool,
    pub animation_speeds: (f32, f32, f32),
    pub animation_random: std::sync::Arc<ee_base::random::RandomStream>,
    pub animation_state: u32,
    pub animation_paused: bool,
    pub terrain: i32,
    pub animations: Vec<(u64, u32)>,

    pub trail: i32,
    pub trail_reads: Vec<u64>,
    pub trail_emissions: Vec<(u64, u64, usize)>,
    pub trail_duration: i32,
    pub wake: i32,
    pub wake_reads: Vec<u64>,
    pub ripple_interval: [u32; 2],
    pub ripple_points: Vec<[f32; 3]>,
    pub ripple_sources: Vec<u64>,
    pub ripple_emissions: Vec<(u64, [f32; 3])>,
    pub velocity: f32,
    pub velocity_reads: Vec<u64>,
    pub command: u32,
    pub command_reads: Vec<(u64, usize)>,
    pub stopped_effects: Vec<u64>,
    pub owner_id: u32,
    pub(super) clock: crate::units::rec::Tick,
    pub health_changes: Vec<(u64, i32)>,
    pub selected_unit: Option<u64>,
    pub panel_resets: usize,
    pub shots: crate::units::ucs_shots::fixture::Shots,
    pub regeneration: crate::combat::EeCombatRegenerateIn,
    pub regeneration_reads: Vec<u64>,
    pub healing: crate::combat::EeCombatHealIn,
    pub physical: [f32; 3],
    pub physical_reads: Vec<u64>,
    pub position: [f32; 3],
    pub position_reads: Vec<(usize, u64)>,
    pub human: bool,
    pub limit: i32,
    pub cargo_rooms: Vec<i32>,
    pub transport: crate::units::ucx_transports::tests::Transport,
    pub grounded: Option<[f32; 3]>,
    pub ground_calls: Vec<(u64, [f32; 3])>,
    pub locations_2d: Vec<[f32; 2]>,
    pub locations_3d: Vec<[f32; 3]>,
    pub forced_move: u64,
    pub new_goal_2d: u64,
    pub start_actions: Vec<(u64, u32)>,
    pub class_actions: Vec<(u64, u64, usize, usize)>,
    pub changed_actions: Vec<u64>,
    pub action_at: usize,
    pub goals_queued: Vec<(u64, u64)>,
    pub copied_goal: u64,
    pub goal_cleared: Vec<u64>,
    pub sea: crate::units::ucg_sea::tests::Sea,
    pub coords: [i32; 2],
    pub coord_reads: Vec<u64>,
    pub tile_queries: Vec<[i32; 2]>,
    pub current_tile: u64,
    pub tile_answer: u64,
    pub tile_results: std::collections::VecDeque<u64>,
    /// Statement count, unit handle and height for each transformation applied.
    pub transform_writes: Vec<(usize, u64, f32)>,
    /// Unit, statements and edits completed when reading its transformation.
    pub transform_reads: Vec<(u64, usize, usize)>,
    pub queue_reads: Vec<(u64, usize)>,
    pub first_goal: u64,
    pub target: u64,
    pub goal_location: Option<[f32; 3]>,
    pub goal_kind: u8,
    pub goal_handle: u64,
    pub goal_queries: Vec<u64>,
    pub linked_unit: u64,
    pub complex_reads: Vec<u64>,
    pub animation_models: BTreeMap<u32, crate::units::animate::EeUnitsAnimateIn>,
    pub model_reads: Vec<(u64, u32)>,
    pub conversion_records:
        Vec<(crate::combat::decide::EeCombatCanConvertIn, crate::combat::decide::EeCombatCanConvertOut)>,
    pub ground: crate::units::ucg_ground::tests::Ground,
    pub volcano_missing: bool,
    pub eruption: Option<(u64, [f32; 3])>,
    pub creation: crate::units::uc_create::ClassProfile,
    pub allocations: Vec<(u64, u64, Placement)>,
    pub attack_goal: u64,
    pub remains: u64,
    pub death_calls: Vec<(u64, u64)>,
    pub death_audio: u64,
    pub sounds_played: Vec<(u64, [f32; 3])>,
    pub farm: Option<u32>,
    pub moves: Vec<(u64, [i32; 2])>,
    pub projectile: u64,
    pub projections_to_tile: Vec<[f32; 3]>,
    pub turret_reads: Vec<usize>,
    pub turret_angles: Vec<f32>,
    pub turret_rate: f32,
    pub turret_models: Vec<u64>,
    pub attack_frame: u32,
    pub fired_shots: Vec<(u64, u64)>,
    pub restored: Vec<u64>,
    pub new_unit: u64,
    pub notices: Vec<CreationEvent>,
    pub projections: Vec<[f32; 3]>,
    pub projected: Option<[f32; 3]>,
    pub levels: Vec<f32>,
    pub leveled: Option<f32>,
    pub creation_reads: Vec<(usize, u64)>,
    /// Number of host calls completed at each edit, target handle and value.
    pub edits: Vec<(usize, u64, UnitEdit)>,
    pub tile_units: BTreeMap<u64, Vec<u64>>,
    pub tag_reads: Vec<u64>,
    pub weapon_count: Option<usize>,
    pub turret: Option<u32>,
    pub planet_units: Vec<u64>,
    pub class_by_unit: BTreeMap<u64, u64>,
    pub class_queries: Vec<u32>,
    pub passengers: u32,
    pub elevation: f32,
    pub launch_tag: Option<crate::units::uc_create::TagChain>,
    pub log: Vec<(i32, u64, i64, i64)>,
    pub floats: BTreeMap<i32, [f32; 4]>,
    pub placement: bool,
    pub placements: Vec<FindPlacement>,
    pub takes: bool,
    pub escape: Option<[f32; 2]>,
    pub regions: crate::combat::regions::EeCombatUnitRegions,
    pub path_marker: bool,
    pub garrison: Vec<Option<u64>>,
    pub building: crate::units::ucb_release::tests::Building,
    pub rings: Vec<(i32, [i32; 4], usize, bool)>,
    pub rest: crate::units::uc_rest::tests::RestFixture,
}

impl Mock {
    pub fn visible(mut self) -> Self {
        self.visible_to_current = true;
        self
    }
    pub fn placed(mut self) -> Self {
        self.on_map = true;
        self
    }
    pub fn during_cinematic(mut self) -> Self {
        self.in_cinematic = true;
        self
    }

    pub fn with_frame(mut self, frame: u32) -> Self {
        self.frame = frame;
        self
    }
    pub fn with_life(mut self, living: &[bool]) -> Self {
        self.life = living.iter().copied().collect();
        self
    }
    pub fn with_production(mut self, time: i32) -> Self {
        self.production = time;
        self
    }
    pub fn with_number(mut self, number: u32) -> Self {
        self.number = number;
        self
    }
    pub fn with_instant_build(mut self) -> Self {
        self.instant = true;
        self
    }

    pub fn with_velocity(mut self, v: f32) -> Self {
        self.velocity = v;
        self
    }
    pub fn with_command(mut self, command: u32) -> Self {
        self.command = command;
        self
    }
    pub fn with_ms(mut self, ms: i32) -> Self {
        self.clock.ms = ms;
        self
    }
    pub fn with_seconds(mut self, seconds: f32) -> Self {
        self.clock.seconds = seconds;
        self
    }
    pub fn allocating(mut self, unit: u64) -> Self {
        self.new_unit = unit;
        self
    }
    pub fn with_physical(mut self, point: [f32; 3]) -> Self {
        self.physical = point;
        self
    }
    pub fn with_position(mut self, point: [f32; 3]) -> Self {
        self.position = point;
        self
    }
    pub fn with_coords(mut self, x: i32, y: i32) -> Self {
        self.coords = [x, y];
        self
    }
    pub fn on_tile(mut self, tile: u64) -> Self {
        self.current_tile = tile;
        self
    }
    pub fn with_tile(mut self, tile: u64) -> Self {
        self.tile_answer = tile;
        self
    }
    pub fn with_tiles(mut self, tiles: &[u64]) -> Self {
        self.tile_results.extend(tiles);
        self
    }
    pub fn with_first_goal(mut self, goal: u64) -> Self {
        self.first_goal = goal;
        self
    }
    pub fn with_target(mut self, target: u64) -> Self {
        self.target = target;
        self
    }
    pub fn with_location(mut self, location: [f32; 3]) -> Self {
        self.goal_location = Some(location);
        self
    }
    pub fn with_goal(mut self, goal: u64) -> Self {
        self.goal_handle = goal;
        self
    }
    pub fn with_goal_kind(mut self, kind: u8) -> Self {
        self.goal_kind = kind;
        self
    }
    pub fn with_complex(mut self, unit: u64) -> Self {
        self.linked_unit = unit;
        self
    }
    pub fn tile_size(mut self, size: i32) -> Self {
        self.creation.tile_size = size;
        self
    }
    pub fn weight(mut self, weight: i32) -> Self {
        self.creation.weight = weight;
        self
    }
    pub fn cruise(mut self, altitude: f32) -> Self {
        self.creation.cruise = altitude;
        self
    }
    pub fn physics(mut self) -> Self {
        self.creation.physics = true;
        self
    }

    pub fn orientation(&self, unit: u64) -> ee_base::math::types::GeOrientation {
        self.edits
            .iter()
            .find_map(|&(_, target, edit)| match edit {
                UnitEdit::Orientation(value) if target == unit => Some(value),
                _ => None,
            })
            .expect("orientation edit")
    }
    pub fn with_passengers(mut self, count: u32) -> Self {
        self.passengers = count;
        self
    }
    pub fn at_height(mut self, height: f32) -> Self {
        self.elevation = height;
        self
    }
    pub fn complex(mut self, complex: i32) -> Self {
        self.creation.complex = complex;
        self
    }
    pub fn unit_type(mut self, unit_type: i64) -> Self {
        self.creation.unit_type = unit_type;
        self
    }
    pub fn pitch(mut self) -> Self {
        self.creation.pitch = true;
        self
    }
    pub fn domains(mut self, domains: u8) -> Self {
        self.creation.domains = domains;
        self
    }
    pub fn edited(&self, unit: u64, change: UnitEdit) -> bool {
        self.edits.iter().any(|&(_, target, edit)| target == unit && edit == change)
    }
    pub fn edit_at(&self, change: UnitEdit) -> usize {
        self.edits.iter().find(|e| e.2 == change).expect("unit edit").0
    }

    pub fn units_at(mut self, tile: u64, units: &[u64]) -> Self {
        self.tile_units.insert(tile, units.to_vec());
        self
    }

    pub fn float(mut self, op: i32, f: [f32; 4]) -> Self {
        self.floats.insert(op, f);
        self
    }
    pub fn ops(&self) -> Vec<i32> {
        self.log.iter().map(|e| e.0).collect()
    }
    pub fn args(&self, op: i32) -> Vec<(u64, i64, i64)> {
        self.log.iter().filter(|e| e.0 == op).map(|e| (e.1, e.2, e.3)).collect()
    }
}

impl UcHost for Mock {
    fn unit_is_wall(&mut self, _: u64) -> bool {
        self.wall
    }
    fn computer_controlled(&mut self, _: u64) -> bool {
        self.computer
    }
    fn unit_can_fly(&mut self, _: u64) -> bool {
        self.flying.is_some()
    }
    fn flight_height(&mut self, _: u64) -> f32 {
        self.flying.unwrap()
    }
    fn launch_projectile(&mut self, class: u64, unit: u64, location: [f32; 3]) {
        self.launches.push((self.edits.len(), class, unit, location));
    }
    fn ground_type(&mut self, _: u64) -> i32 {
        self.rest.terrain
    }
    fn on_map_edge(&mut self, xy: [i32; 2]) -> bool {
        self.rest.edges.push(xy);
        false
    }

    fn next_part(&mut self, unit: u64) -> u64 {
        self.next_parts.get(&unit).copied().unwrap_or_default()
    }
    fn previous_part(&mut self, unit: u64) -> u64 {
        self.previous_parts.get(&unit).copied().unwrap_or_default()
    }
    fn set_projectile_owner(&mut self, shot: u64, owner: u64) {
        self.owners.push((shot, owner));
    }
    fn assign_unit_goal(&mut self, unit: u64, goal: u64) {
        self.assigned.push((unit, goal));
    }
    fn ground_attack(&mut self, location: [f32; 3]) -> u64 {
        self.attacks.push(location);
        77
    }

    fn sound_parameters(&mut self, _: crate::units::uc_body::UnitSound) -> [f32; 3] {
        self.sound_params
    }
    fn unit_audio(&self, _: u64) -> crate::units::audio::UnitAudio {
        Default::default()
    }
    fn model_sounds(&self, _: u64, _: Option<usize>) -> [u64; 2] {
        [0; 2]
    }

    fn drop_unit_path(&mut self, unit: u64) {
        self.path_drops.push((unit, self.log.len(), self.edits.len()));
    }
    fn cinematic(&self) -> bool {
        self.in_cinematic
    }
    fn seen_by_current(&mut self, u: u64) -> bool {
        self.seen_reads.push((self.log.len(), u));
        self.visible_to_current
    }
    fn has_tile_node(&self, _: u64) -> bool {
        self.on_map
    }

    fn animation_input(
        &mut self,
        _: u64,
        _: u64,
    ) -> (Option<crate::units::animate::EeUnitsAnimateIn>, std::sync::Arc<ee_base::random::RandomStream>) {
        (None, self.animation_random.clone())
    }
    fn animation_clock(&mut self, _: u64, unit: u64, input: &mut crate::units::animate::EeUnitsAnimateIn) {
        input.tick_ms = self.tick_ms() as u32;
        input.time = self.animation_time;
        input.frame = self.animation_frame(unit);
        if !input.paused && input.speed_scaled {
            input.velocity = self.unit_velocity(unit);
            (input.max_velocity, input.yaw_velocity, input.max_angular_velocity) = self.animation_speeds;
        }
    }
    fn fires_over_walls(&mut self, _: u64) -> bool {
        self.fires_over_walls
    }
    fn animation_state(&mut self, _: u64) -> u32 {
        self.animation_state
    }
    fn animation_paused(&mut self, _: u64) -> bool {
        self.animation_paused
    }
    fn animation_frame(&mut self, _: u64) -> u32 {
        self.frame
    }
    fn foundation(&mut self, unit: u64) -> bool {
        self.foundation_reads.push(unit);
        false
    }
    fn update_unit_tile(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
        self.tile_updates.push((unit, self.edits.len(), [m[0][3], m[1][3], m[2][3]]));
    }
    fn step_physics(&mut self, class: u64, unit: u64) {
        self.ticks.push(TickCall::Physics(class, unit));
    }
    fn advance_orbitals(&mut self, unit: u64) {
        self.ticks.push(TickCall::Orbitals(unit));
    }
    fn advance_camouflage(&mut self, class: u64, unit: u64) {
        self.ticks.push(TickCall::Camouflage(class, unit));
    }
    fn advance_effects(&mut self, class: u64, unit: u64) {
        self.ticks.push(TickCall::Effects(class, unit));
    }
    fn advance_rot(&mut self, unit: u64) -> i32 {
        self.ticks.push(TickCall::Rot(unit));
        self.rot_time
    }
    fn decay_resources(&mut self, unit: u64) {
        self.ticks.push(TickCall::Resources(unit));
    }
    fn advance_combat_timers(&mut self, unit: u64) {
        self.ticks.push(TickCall::CombatTimers(unit));
        self.timers_at = self.log.len();
    }
    fn farm_type(&mut self, _: u64) -> u32 {
        self.farm.unwrap_or_default()
    }
    fn farm_owner(&mut self, _: u64, _: u64) -> Option<u32> {
        self.farm.map(|_| 0)
    }
    fn move_unit_to(&mut self, unit: u64, xy: [i32; 2]) {
        self.moves.push((unit, xy));
    }
    fn projectile_class(&mut self, _: u64) -> u64 {
        self.projectile
    }
    fn closest_launch_tile(&mut self, point: [f32; 3]) -> [i32; 2] {
        self.projections_to_tile.push(point);
        [0, 0]
    }
    fn turret_yaw(&mut self, _: u64, index: usize) -> f32 {
        self.turret_reads.push(index);
        self.turret_angles.get(index).copied().unwrap_or_default()
    }
    fn turret_motion(&mut self, _: u64) -> (f32, f32, f32) {
        (0., self.turret_rate, self.clock.seconds)
    }
    fn turret_parts(&mut self, unit: u64) -> Vec<crate::units::turret::EeUnitsTurretPart> {
        self.turret_models.push(unit);
        self.turret_angles
            .iter()
            .map(|&angle| crate::units::turret::EeUnitsTurretPart { angle, ..Default::default() })
            .collect()
    }
    fn attack_animation(&mut self, unit: u64) -> crate::units::animate::EeUnitsAnimateIn {
        let mut frames = crate::units::animate::EeUnitsAnimateIn { state: self.attack_frame, ..Default::default() };
        self.animation_model(unit, &mut frames);
        frames
    }
    fn fire_shot(&mut self, class: u64, unit: u64) {
        self.fired_shots.push((class, unit));
    }
    fn restore_health(&mut self, unit: u64) {
        self.restored.push(unit);
    }
    fn stray_distance(&mut self) -> f32 {
        0.25
    }
    fn shot(&mut self, class: u64, unit: u64) -> super::uc_create::Shot {
        let projectile = self.projectile_class(class);
        let unit_type = self.unit_type_id(unit);
        let has_special = self.class_profile(class).special_attack;
        let tag = self.weapon_tag(unit);
        let building = self.class_profile(class).category == super::uc_create::CATEGORY_BUILDING;
        let bomb = projectile != 0 && self.class_profile(projectile).category == super::uc_create::CATEGORY_BOMB;
        let mut location = ee_base::math::types::GeTransformation::IDENTITY;
        self.read_transform(unit, &mut location.m);
        super::uc_create::Shot {
            projectile,
            unit_type,
            special: false,
            has_special,
            tag,
            building,
            bomb,
            location,
            scale: self.unit_stats_scale(unit),
        }
    }
    fn special_shot(&mut self, _: u64, _: bool) -> super::uc_create::SpecialShot {
        super::uc_create::SpecialShot::Ordinary
    }
    fn weapon_tag(&mut self, _: u64) -> u32 {
        0
    }
    fn unit_stats_scale(&mut self, _: u64) -> f32 {
        0.
    }

    fn living(&mut self, unit: u64) -> bool {
        self.life_reads.push(unit);
        self.life.pop_front().unwrap_or(false)
    }
    fn sound_schedule(&self, _: u64) -> Option<(u32, u32, crate::units::audio::UnitAudio)> {
        None
    }
    fn instant_build(&self, _unit: u64) -> bool {
        self.instant
    }
    fn production_time(&self, _unit: u64) -> i32 {
        self.production
    }
    fn play_animation(&mut self, unit: u64, animation: u32) {
        self.animations.push((unit, animation));
    }

    fn unit_player_id(&mut self, _: u64) -> u32 {
        self.owner_id
    }
    fn stop_unit_effect(&mut self, unit: u64) {
        self.stopped_effects.push(unit)
    }
    fn unit_command(&mut self, unit: u64) -> u32 {
        self.command_reads.push((unit, self.log.len()));
        self.command
    }
    fn tick_ms(&mut self) -> i32 {
        self.clock.ms
    }

    fn advance_trail(&mut self, unit: u64) -> bool {
        self.trail_reads.push(unit);
        if self.trail <= 0 {
            return false;
        }
        let left = super::uc_body::trail_remaining(self.trail, self.clock.ms);
        self.edit_unit(unit, UnitEdit::TrailTimer(left));
        true
    }
    fn emit_trail(&mut self, class: u64, unit: u64) -> Option<i32> {
        self.trail_emissions.push((class, unit, self.edits.len()));
        Some(self.trail_duration)
    }
    fn wake_timer(&mut self, unit: u64) -> i32 {
        self.wake_reads.push(unit);
        self.wake
    }
    fn ripple_step(&mut self, _: u64, unit: u64) -> Option<crate::units::uc_anim::RippleStep> {
        use crate::units::uc_anim::RippleStep;
        if self.current_tile == 0 || !RippleStep::water(self.terrain) {
            return None;
        }
        Some(RippleStep {
            timer: self.wake_timer(unit),
            rate: self.group_inverse.unwrap_or(0.25) * self.unit_velocity(unit),
            interval: self.ripple_interval,
            tick: self.clock.ms,
        })
    }
    fn ripple_points(&mut self, unit: u64) -> usize {
        self.ripple_sources.push(unit);
        self.ripple_points.len()
    }
    fn physical_scale(&mut self, _: u64) -> f32 {
        1.
    }
    fn ripple_offset(&mut self, _: u64, index: usize) -> ee_base::math::types::Ge3DPoint {
        let [x, y, z] = self.ripple_points[index];
        ee_base::math::types::Ge3DPoint::new(x, y, z)
    }
    fn emit_ripple(&mut self, class: u64, at: &ee_base::math::types::GeTransformation) {
        self.ripple_emissions.push((class, [at.m[0][3], at.m[1][3], at.m[2][3]]));
    }
    fn unit_velocity(&mut self, unit: u64) -> f32 {
        self.velocity_reads.push(unit);
        self.velocity
    }
    fn new_attack_goal(&mut self, _: u64, _: u64) -> u64 {
        self.attack_goal
    }
    fn remains_site(&mut self, class: u64, unit: u64) -> Option<crate::units::uc_create::RemainsSite> {
        let mut transform = ee_base::math::types::GeTransformation::IDENTITY;
        self.read_transform(unit, &mut transform.m);
        if self.remains == 0 {
            return None;
        }
        Some(crate::units::uc_create::RemainsSite {
            class: self.remains,
            transform,
            tile: self.tile_coords(unit),
            size: self.class_profile(class).tile_size,
            human: self.human_owner(unit),
        })
    }
    fn place_death_class(&mut self, class: u64, unit: u64) {
        self.death_calls.push((class, unit));
    }
    fn death_sound(&mut self, _: u64) -> crate::units::audio::Cue {
        crate::units::audio::Cue::mock(self.death_audio)
    }
    fn play_death_sound(&mut self, sound: crate::units::audio::Cue, parameters: [f32; 3]) {
        self.sounds_played.push((sound.handle, parameters));
    }
    fn new_location(&mut self, p: [f32; 3]) -> u64 {
        self.locations_3d.push(p);
        self.forced_move
    }
    fn is_land_building(&mut self, _: u64) -> bool {
        false
    }
    fn spawn_at(&mut self, class: u64, creator: Option<u64>, m: [[f32; 4]; 4], player: i32) -> u64 {
        self.spawn_points.push((class, creator.unwrap_or_default(), m, player));
        self.new_unit
    }
    fn spawn_on_tile(&mut self, class: u64, creator: Option<u64>, tile: [i32; 2], player: i32) -> u64 {
        self.spawn_tiles.push((class, creator.unwrap_or_default(), tile, player));
        self.new_unit
    }
    fn allocate_unit(&mut self, class: u64, player: u64, placement: Placement) -> u64 {
        self.allocations.push((class, player, placement));
        self.new_unit
    }
    fn attach_effect(&mut self, unit: u64, _: crate::world::effects::Provider, effect: u64, keep: bool) {
        self.notices.push(CreationEvent::Attach { unit, effect, keep });
    }
    fn created(&mut self, _class: u64, event: CreationEvent) {
        self.notices.push(event);
    }
    fn placement_world(&mut self, _: u64, _: usize) -> crate::units::uc_body::PlacementWorld {
        Default::default()
    }
    fn project_ground(&mut self, _map: u64, point: [f32; 3]) -> [f32; 3] {
        self.projections.push(point);
        self.projected.unwrap_or(point)
    }
    fn level_ground(&mut self, _class: u64, _map: u64, _xy: [i32; 2], height: &mut f32) {
        self.levels.push(*height);
        if let Some(z) = self.leveled {
            *height = z;
        }
    }
    fn world_position(&mut self, unit: u64) -> [f32; 3] {
        self.position_reads.push((self.log.len(), unit));
        self.position
    }
    fn physical_position(&mut self, unit: u64) -> [f32; 3] {
        self.physical_reads.push(unit);
        self.physical
    }
    fn unit_tile(&mut self, _unit: u64) -> u64 {
        self.current_tile
    }
    fn tile_coords(&mut self, unit: u64) -> [i32; 2] {
        self.coord_reads.push(unit);
        self.coords
    }
    fn class_by_type(&mut self, unit_type: u32) -> (u64, crate::units::uc_create::ClassProfile) {
        self.class_queries.push(unit_type);
        (0, self.creation)
    }
    fn class_of_unit(&mut self, unit: u64) -> u64 {
        self.class_by_unit.get(&unit).copied().unwrap_or_default()
    }
    fn passenger_count(&self, _: u64) -> u32 {
        self.passengers
    }
    fn ground_height(&self, _: u64) -> f32 {
        self.elevation
    }
    fn unit_ground_height(&self, _: u64) -> f32 {
        self.elevation
    }
    fn set_land_planet(&mut self, unit: u64) {
        self.planet_units.push(unit);
    }
    fn tile_at(&mut self, xy: [i32; 2]) -> u64 {
        self.tile_queries.push(xy);
        self.tile_results.pop_front().unwrap_or(self.tile_answer)
    }

    fn apply_transform(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
        self.transform_writes.push((self.log.len(), unit, m[2][3]));
    }
    fn read_transform(&mut self, unit: u64, _: &mut [[f32; 4]; 4]) {
        self.transform_reads.push((unit, self.log.len(), self.edits.len()));
    }
    fn queued_goal_at(&mut self, _: u64, _: usize, _: usize) -> Option<u64> {
        None
    }
    fn first_queued_goal(&mut self, unit: u64, queue: usize) -> u64 {
        self.queue_reads.push((unit, queue));
        self.first_goal
    }
    fn attack_unit_target(&mut self, _goal: u64) -> u64 {
        self.target
    }
    fn read_goal_location(&mut self, _goal: u64, point: &mut [f32; 3]) {
        if let Some(p) = self.goal_location {
            *point = p;
        }
    }

    fn ground_location(&mut self, class: u64, at: &mut [f32; 3]) {
        self.ground_calls.push((class, *at));
        if let Some(p) = self.grounded {
            *at = p;
        }
    }
    fn new_location_2d(&mut self, xy: [f32; 2]) -> u64 {
        self.locations_2d.push(xy);
        self.new_goal_2d
    }
    fn start_unit_action(&mut self, unit: u64, action: u32) {
        self.action_at = self.log.len();
        self.start_actions.push((unit, action));
    }
    fn class_action_changed(&mut self, class: u64, unit: u64) {
        self.class_actions.push((class, unit, self.log.len(), self.edits.len()));
    }
    fn unit_action_changed(&mut self, unit: u64) {
        self.changed_actions.push(unit)
    }
    fn human_owner(&mut self, _: u64) -> bool {
        self.human
    }
    fn unit_type_id(&mut self, _: u64) -> u32 {
        self.creation.unit_type as u32
    }
    fn paratrooper_bomber(&mut self, _: u64) -> bool {
        false
    }
    fn population_limit(&mut self, _: u64) -> i32 {
        self.limit
    }
    fn cargo_room(&mut self, _: u64) -> i32 {
        self.cargo_rooms.remove(0)
    }
    fn goal_suits(&mut self, _: u64, _: u64) -> bool {
        self.copied_goal != 0
    }
    fn clone_goal(&mut self, _: u64) -> u64 {
        self.copied_goal
    }
    fn queue_goal(&mut self, unit: u64, goal: u64) {
        self.goals_queued.push((unit, goal))
    }
    fn clear_goal_queue(&mut self, unit: u64) {
        self.goal_cleared.push(unit)
    }
    fn complex_handle(&mut self, unit: u64) -> u64 {
        self.complex_reads.push(unit);
        self.linked_unit
    }
    fn current_goal(&mut self, _unit: u64) -> u64 {
        self.shots.events.push(crate::units::ucs_shots::fixture::Event::Goal);
        self.goal_handle
    }
    fn goal_type(&mut self, goal: u64) -> u8 {
        self.goal_queries.push(goal);
        self.goal_kind
    }
    fn set_unit_hit_points(&mut self, unit: u64, hit_points: i32) {
        self.health_changes.push((unit, hit_points));
    }
    fn refresh_active_group(&mut self, unit: u64) {
        if self.selected_unit == Some(unit) {
            self.panel_resets += 1;
        }
    }
    fn regeneration_input(
        &mut self,
        unit: u64,
        garrison: bool,
    ) -> Option<(crate::combat::EeCombatRegenerateIn, FormulaTrace)> {
        if (garrison && (self.healing.healing == 0 || self.passenger_count(unit) == 0)) || self.cinematic() {
            return None;
        }
        self.regeneration_reads.push(unit);
        Some((self.regeneration, Default::default()))
    }
    fn healing_input(
        &mut self,
        scan: &mut crate::units::uc_body::GarrisonScan,
    ) -> Option<(u64, crate::combat::EeCombatHealIn)> {
        scan.remaining(self.passenger_count(scan.carrier))
            .find_map(|index| Some((self.garrison.get(index as usize).copied().flatten()?, self.healing)))
    }

    fn animation_model(&mut self, unit: u64, input: &mut crate::units::animate::EeUnitsAnimateIn) {
        self.model_reads.push((unit, input.state));
        if let Some(frames) = self.animation_models.get(&input.state) {
            *input = crate::units::animate::EeUnitsAnimateIn { state: input.state, paused: input.paused, ..*frames };
        }
    }
    fn class_profile(&mut self, class: u64) -> crate::units::uc_create::ClassProfile {
        self.creation_reads.push((self.log.len(), class));
        self.creation
    }
    fn terrain_tilt(
        &mut self,
        map: u64,
        _location: &ee_base::math::types::GeTransformation,
        axis: crate::terrain::ground::SlopeAxis,
    ) -> f32 {
        use crate::terrain::ground::SlopeAxis;
        match axis {
            SlopeAxis::Pitch => self.pitch_maps.push(map),
            SlopeAxis::Roll => self.roll_maps.push(map),
        }
        0.
    }

    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        self.edits.push((self.log.len(), unit, edit));
    }

    fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
        self.tile_units.get(&tile).cloned().unwrap_or_default()
    }

    fn capture_formula(&mut self, _trace: FormulaTrace, record: crate::combat::captured::UnitCapture<'_>) {
        use crate::combat::captured::UnitCapture;
        match record {
            UnitCapture::Launch { tag, .. } => self.launch_tags.push(u64::from(tag)),
            UnitCapture::Impact { water, .. } => {
                self.shots.events.push(crate::units::ucs_shots::fixture::Event::Capture(water))
            }
            UnitCapture::CanConvert { input, output } => self.conversion_records.push((*input, *output)),
        }
    }
}

impl UcRust for Mock {
    fn find_placement(&mut self, p: &FindPlacement, m: &mut [[f32; 4]; 4]) -> bool {
        self.placements.push(*p);
        m[2][3] = -1.0;
        self.placement
    }
    fn dock_ship_placement(
        &mut self,
        _point: [f32; 3],
        _class: u64,
        _unit: u64,
        _face: bool,
        _facing_only: bool,
        _m: &mut [[f32; 4]; 4],
    ) -> bool {
        unreachable!("no body here docks")
    }
    fn can_stand_on(&mut self, _x: i32, _y: i32, _unit: u64) -> bool {
        unreachable!("no body here tests standing")
    }
}

impl UcCreateRust for Mock {
    fn block_takes(&mut self, _player: u64, _unit_type: i32, _x: i32, _y: i32, _w: i32, _h: i32) -> bool {
        self.takes
    }
    fn escape_point(&mut self, _unit: u64) -> Option<[f32; 2]> {
        self.escape
    }
    fn weapon_points(&mut self, unit: u64) -> (Option<usize>, FormulaTrace) {
        self.tag_reads.push(unit);
        (self.weapon_count, Default::default())
    }
    fn turret_part(&mut self, _: u64) -> Option<(u32, FormulaTrace)> {
        self.turret.map(|p| (p, Default::default()))
    }
    fn tag_chain(&mut self, _unit: u64, _index: usize) -> Option<crate::units::uc_create::TagChain> {
        self.launch_tag.take()
    }
}

impl UcRegions for Mock {
    fn region_member(&mut self, simple: u64) -> Option<([i32; 2], u64)> {
        (self.on_map && !self.path_marker).then(|| (self.tile_coords(simple), self.complex_handle(simple)))
    }
    fn edit_regions(&mut self, edit: impl FnOnce(&mut crate::combat::regions::EeCombatUnitRegions)) {
        edit(&mut self.regions);
    }
}
