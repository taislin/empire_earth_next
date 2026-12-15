//! `EEComplexUnit`'s bodies over its C++ members (the units' lane, round 6; were EEComplexUnit.cpp): `Kill`,
//! `Invalidate`, `StartProduction`, `SetBuilt`, `SetAnimation`, `PayInsurance`, `FindContacts`, `StartAction`. Every
//! service call runs in the original order. Record reads and changes release the world before any callback.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]
use crate::units::cu_records::{Change, ClassField, DeathSwap, Field, FloatField, Link, Query, RecordQuery};

/// `kUnitTypePathPoint`, `kUnitTypeFarm`, `kUnitTypeCitizen`, `kUnitTypeFemaleCitizen`, the granaries
const UNIT_TYPE_PATH_POINT: i64 = 0xdf;
const UNIT_TYPE_FARM: i64 = 0x2a;
const UNIT_TYPE_CITIZEN: i64 = 0x20;

const UNIT_TYPE_FEMALE_CITIZEN: i64 = 0x1e0;
const UNIT_TYPE_GRANARY: i64 = 0x34;
const UNIT_TYPE_GRANARY_IMPROVED: i64 = 0x2ba;
/// the building categories of the dead-unit statistics (building, building 19, gate, mining building, fortress)
const BUILDING_CATEGORIES: [i64; 5] = [2, 0x13, 0x19, 0x18, 0x1d];
/// `kUnitCategoryPlanetSpaceship`
const CATEGORY_PLANET_SPACESHIP: i64 = 0x22;
/// `kMovementSpace`
const MOVEMENT_SPACE: i64 = 8;
/// `kTechNone`
const TECH_NONE: i64 = 100000;
/// `kActionDying`, `kActionKill` (the dying actions' range)
const ACTION_DYING: u32 = 6000;
const ACTION_KILL: u32 = 6005;
/// `kResourceRefundThresholds` (PayInsurance's notices)
const REFUND_THRESHOLDS: [i32; 11] = [100, 200, 300, 400, 500, 1000, 2000, 3000, 4000, 5000, 10000];
/// `kMinimumFootprint` (FindContacts)
const MINIMUM_FOOTPRINT: f32 = 1.0;

/// A graphic belongs to the library of the world that resolved its unit.
/// Keep the owner alive across callbacks without keeping the unit borrowed.
pub struct AnimationModel {
    pub(super) handle: u64,
    #[cfg(not(test))]
    pub(super) assets: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
}

#[cfg(not(test))]
impl AnimationModel {
    pub(super) fn fields(&self) -> Option<ee_data::tables::EeDataGraphicObjectFields> {
        if self.handle == 0 {
            return None;
        }
        self.assets.graphics.fields(self.handle)
    }
}

/// A positive area template index is scoped to the owner's effect table.
/// No arena borrow survives the media callbacks made during construction.
pub struct AreaTemplate {
    pub(super) variant: usize,
    pub(super) index: u32,
    pub(super) records: std::sync::Arc<crate::tech::area_records::AreaRecords>,
}

impl AreaTemplate {
    pub(super) fn read(world: &crate::World, upgrade: u64, slot: usize) -> Option<Self> {
        let index = *world.upgrade(upgrade)?.fields.mAreaEffectTemplates.get(slot)?;
        (index > 0).then(|| Self {
            variant: crate::world::view::game_variant_id(world),
            index: index as u32,
            records: world.shared.areas.clone(),
        })
    }
    #[cfg(test)]
    pub(super) fn recorded(index: i64) -> Option<Self> {
        (index > 0).then(|| Self { variant: 0, index: index as u32, records: Default::default() })
    }
}

pub trait UnitProperties {
    fn keep_strongest(&mut self, unit: u64);
    fn release_container(&mut self, unit: u64);
    #[cfg(test)]
    fn held_clear_holder(&mut self, unit: u64, index: i64);
    #[cfg(test)]
    fn held_dereference(&mut self, unit: u64, index: i64);
    fn build_target_dereference(&mut self, unit: u64, index: i64);
    fn build_queue(&mut self, unit: u64, step: crate::units::cu_world::BuildQueueStep) -> Option<u64>;
    fn citizen_front_dereference(&mut self, unit: u64, target: u64);
    fn cargo_dereference_at(&mut self, unit: u64, index: i64);
    fn first_queue_len(&mut self, unit: u64) -> usize;
    fn queue_front_goal(&mut self, unit: u64, queue: usize) -> u64;
    fn queue_goal_count(&mut self, unit: u64, queue: usize) -> usize;
    #[cfg(test)]
    fn unit_goal_count(&mut self, other: u64, queue: usize) -> usize;
    fn queue_goal_at(&mut self, unit: u64, slot: (usize, usize)) -> u64;
    #[cfg(test)]
    fn unit_goal_at(&mut self, other: u64, slot: (usize, usize)) -> u64;
    fn goal_changed(&mut self, unit: u64, goal: u64, slot: (usize, usize)) -> bool;
    #[cfg(test)]
    fn stats_area_template(&mut self, unit: u64, index: usize) -> Option<AreaTemplate>;
    fn model_start_frame(&mut self, graphic: &AnimationModel, part: i64) -> i32;
    fn model_last_frame(&mut self, graphic: &AnimationModel, part: i64) -> i32;
    fn model_sound1_frame(&mut self, graphic: &AnimationModel, part: i64) -> u32;
    fn model_sound2_frame(&mut self, graphic: &AnimationModel, part: i64) -> u32;
    fn graphic_start_frame(&mut self, graphic: &AnimationModel, part: i64) -> u32;
    fn graphic_frame_count(&mut self, graphic: &AnimationModel, part: i64) -> u32;
    fn graphic_last_frame(&mut self, graphic: &AnimationModel, part: i64) -> u32;
    fn refund_total(&mut self, player: u64, index: i64) -> i32;
    fn resource(&mut self, player: u64, index: i64) -> i32;
    fn set_refund_total(&mut self, player: u64, refund: (i64, i64));
    fn add_contact(&mut self, owner: u64, other: u64);
    fn replace_cargo_with_this(&mut self, unit: u64, replacement: (u64, u64));
    fn unit_start_action(&mut self, other: u64, action: i64);
    fn part_atc_add_airport(&mut self, part: u64, controller: (u64, i64));
    fn cargo_added(&mut self, unit: u64, cargo: u64, flag: bool);
    fn cargo_removed(&mut self, unit: u64, cargo: u64);
    fn cargo_unloaded(&mut self, unit: u64, cargo: u64);
    fn map_tile(&mut self, x: i64, y: i64) -> u64;
    fn can_stand_on(&mut self, unit: u64, tile: (i64, i64)) -> bool;
    fn move_to_tile(&mut self, unit: u64, tile: (i32, i32));
    fn move_to_update(&mut self, unit: u64, update: bool, tile: (i32, i32));
    fn tile_destination(&mut self, x: i64, y: i64, dest: &mut [f32; 4]);
    fn move_to_location(&mut self, unit: u64, update: bool, point: [f32; 2]);

    fn command_type(&mut self, unit: u64) -> u32;
    fn unit_tile(&mut self, unit: u64) -> u64;
    fn goal_queue_count(&mut self, unit: u64) -> usize;
    #[cfg(test)]
    fn hold_peer(&mut self, unit: u64, other: u64);
    fn create_death_unit(&mut self, unit: u64);
    fn start_action(&mut self, unit: u64, action: i64);
    fn play_effect(&mut self, unit: u64, technology: i64);
    fn clear_goals(&mut self, unit: u64);
    fn update_jit(&mut self, unit: u64);
    fn kill_cargo(&mut self, unit: u64);
    fn cancel_queued_production(&mut self, unit: u64);
    fn release_fire_effect(&mut self, unit: u64);
    fn release_conversion_effect(&mut self, unit: u64);
    fn update_camouflage(&mut self, unit: u64, action: i64);
    fn update_camouflage_command(&mut self, unit: u64);
    fn relink_inactive_part(&mut self, unit: u64, part: u64);
    fn add_build_target_unit(&mut self, unit: u64, target: u64);
    fn release_cargo(&mut self, unit: u64, cargo: u64);
    fn take_off_map(&mut self, unit: u64, other: u64);
    fn set_animation_state(&mut self, unit: u64, animation: i64);
    fn update_water_state_off(&mut self, unit: u64);
    fn set_hit_points(&mut self, unit: u64, hit_points: i64);
    fn clear_gathered_resource(&mut self, unit: u64);
    fn clear_goal_queue(&mut self, unit: u64, index: usize);
    fn pay_insurance(&mut self, unit: u64, amount: f32);
    fn copy_animation(&mut self, unit: u64, other: u64);
    fn clear_holder(&mut self, unit: u64);
    fn set_owner(&mut self, unit: u64, owner: u64);
    fn release_heal_effect(&mut self, unit: u64);
    fn release_sound(&mut self, unit: u64);
    fn copy_sound(&mut self, unit: u64, other: u64);
    fn set_animation_frame(&mut self, unit: u64, frame: i64);
    fn copy_animation_frame(&mut self, unit: u64, other: u64);
    fn patrol_remove(&mut self, unit: u64, group: u64);
    fn patrol_dereference(&mut self, unit: u64, group: u64);

    fn atc_remove_airport(&mut self, unit: u64, traffic_type: i64);
    fn atc_remove_cargo(&mut self, unit: u64, traffic_type: i64);
    fn atc_add_airport(&mut self, unit: u64, traffic_type: i64);
    fn atc_clear_airport_queue(&mut self, unit: u64, queue: i64);
    fn approach_attach(&mut self, unit: u64);
    fn model_frame(&mut self, unit: u64) -> u32;
    fn unit_player(&mut self, unit: u64) -> u64;
    fn location_x(&mut self, unit: u64) -> f32;
    fn location_y(&mut self, unit: u64) -> f32;
    #[cfg(test)]
    fn goal_kind_of(&mut self, unit: u64, goal: u64) -> u8;
    fn in_reach(&mut self, unit: u64, target: u64) -> bool;
    fn cloaked_enemy(&mut self, unit: u64) -> bool;
    fn not_current_player(&mut self, unit: u64) -> bool;
    #[cfg(test)]
    fn current_player_handle(&mut self, unit: u64) -> u64;
    fn drop_path(&mut self, unit: u64);
    fn drop_finished_goals(&mut self, unit: u64);
    fn is_transport(&mut self, unit: u64) -> bool;
    fn is_air_base(&mut self, unit: u64) -> bool;
    fn water_level(&mut self, unit: u64) -> Option<i8>;
    fn complex_unit(&mut self, unit: u64, other: u64) -> u64;
    #[cfg(test)]
    fn game_time(&mut self, unit: u64) -> u32;
    #[cfg(test)]
    fn unit_goal_queue_count(&mut self, unit: u64, other: u64) -> usize;
    fn queued_goal(&mut self, unit: u64, index: i64) -> u64;
    fn refresh_goals(&mut self, unit: u64);
}

pub trait UnitServices {
    #[cfg(test)]
    fn edit_unit(&mut self, unit: u64, edit: crate::units::uc_body::UnitEdit);
    #[cfg(test)]
    fn resolve_action(&mut self, unit: u64, action: i32) -> Option<crate::ids::ActionHandle>;
    fn set_land_planet(&mut self, unit: u64);
    fn refund_technology(&mut self, unit: u64, node: u64, fraction: f32);
    fn part_unit_completed(&mut self, part: u64, player: u64);
    fn player_views(&mut self, part: u64, player: i64) -> bool;
    fn player_selected_views(&mut self, part: u64, player: i64) -> bool;
    fn player_update_selection(&mut self, part: u64, player: i64);
    fn player_clear_selected_viewed(&mut self, part: u64, player: i64);
    fn set_off_map_reason(&mut self, other: u64, reason: i64);
    fn flies_over(&mut self, unit: u64, selected: Option<std::num::NonZeroU64>) -> bool;
    fn class_is_aircraft(&mut self, unit: u64, selected: Option<std::num::NonZeroU64>) -> bool;
    fn transport_domains(&mut self, unit: u64) -> u8;
    fn transport_unload_range(&mut self, unit: u64) -> f32;
    fn capture_in_reach(&mut self, unit: u64, target: u64, result: (bool, i64));
    fn capture_can_reach(&mut self, unit: u64, target: u64, result: bool);
    fn capture_bordering(&mut self, unit: u64, target: u64, result: bool);
    fn sight_on(&mut self, unit: u64, tile: (i64, i64));
    fn sight_off(&mut self, unit: u64, tile: (i64, i64));
    fn kill_part(&mut self, part: u64, killed: bool);
    fn kill_unit(&mut self, other: u64);
    fn unit_kill(&mut self, unit: u64, flags: i64);
    fn unit_remove(&mut self, unit: u64);
    fn unit_load_media(&mut self, unit: u64, foundation: bool);
    fn remove_cloak_effect(&mut self, unit: u64);
    fn random_point_ahead(&mut self, unit: u64, point: &mut [f32; 4]) -> bool;
    fn part_set_away(&mut self, part: u64);
    fn in_reach_of(&mut self, unit: u64, other: u64) -> bool;
    fn get_position(&mut self, unit: u64, position: &mut [f32; 4]);
    fn distance_squared_to_tile(&mut self, unit: u64, tile: (i64, i64)) -> f32;
    fn unit_container_dereference(&mut self, other: u64);
    fn holder_release(&mut self, unit: u64);
    fn unit_init(&mut self, unit: u64, identity: (u64, i64));
    fn unit_checksum(&mut self, flags: i64) -> i32;
    fn sound_parameters(&mut self, unit: u64, sound: u64, parameters: &mut [f32; 4]);
    fn has_swim_animation(&mut self, unit: u64) -> bool;
    fn is_swimming(&mut self, unit: u64) -> bool;
    #[cfg(test)]
    fn fanaticism_period(&mut self) -> i32;
    #[cfg(test)]
    fn fanaticism_param(&mut self, index: i64) -> f32;

    fn reference_other(&mut self, unit: u64, other: u64);
    #[cfg(test)]
    fn clear_references(&mut self, unit: u64);
    fn reset_complex(&mut self, unit: u64);
    #[cfg(test)]
    fn free_node(&mut self, unit: u64);
    fn reset_rts(&mut self, unit: u64);
    fn generated_count(&mut self, unit: u64) -> usize;
    fn reset_unit(&mut self, unit: u64);
    fn action_changed(&mut self, unit: u64);
    fn unit_action_changed(&mut self, unit: u64, other: u64);
    fn unit_copy_from(&mut self, unit: u64, other: u64);

    fn unit_taken(&mut self, unit: u64, suppress: bool);
    fn update_free_unit_power(&mut self, unit: u64, player: u64);
    fn can_produce(&mut self, unit: u64, technology: i64) -> bool;
    fn pay(&mut self, unit: u64, node: u64);
    fn can_afford(&mut self, unit: u64, node: u64) -> bool;
    fn hero_count(&mut self, unit: u64) -> i32;
    fn part_owner(&mut self, unit: u64, part: u64) -> u64;
    fn off_map_info(&mut self, unit: u64, cargo: u64) -> u64;
    fn deselect(&mut self, unit: u64, part: u64);
    fn is_land_building(&mut self, unit: u64) -> bool;
    fn part_is_land_building(&mut self, unit: u64, part: u64) -> bool;
    fn affecting_count(&mut self, unit: u64) -> usize;
    fn transport_class(&mut self, unit: u64) -> u64;
    fn transport_has_room(&mut self, unit: u64, check: crate::units::cu_cargo::RoomCheck) -> bool;
    fn show_local_refund(&mut self, unit: u64) -> Option<u64>;
    fn show_teleport_arrival(&mut self, unit: u64, cargo: u64);
    fn reference_unit(&mut self, unit: u64);
    fn sight_on_here(&mut self, unit: u64);
    fn part_sight_off(&mut self, unit: u64, part: u64);
    fn part_sight_on(&mut self, unit: u64, part: u64);
    fn other_is_foundation(&mut self, unit: u64, other: u64) -> bool;
    fn add_dead_statistic(&mut self, unit: u64) -> i32;
    fn unit_dead_statistic(&mut self, unit: u64, cargo: u64) -> i32;
    fn dereference(&mut self, unit: u64, other: u64);
    #[cfg(test)]
    fn unit_free_node(&mut self, unit: u64);
    fn floor_coordinate(&mut self, unit: u64, value: f32) -> i32;
    fn float_to_long(&mut self, unit: u64, value: f32) -> i32;
}

pub trait UnitActions {
    fn set_scaled_model(&mut self, unit: u64, model: u64);
    fn dereference_sound(&mut self, unit: u64);
    fn reference_sound(&mut self, unit: u64);
    fn stop_sound(&mut self, unit: u64, unless_looping: bool);
    fn play_frame_sound(&mut self, unit: u64, sound: u64, parameters: &mut [f32; 4]);
    #[cfg(test)]
    fn clear_model(&mut self, unit: u64);
    #[cfg(test)]
    fn area_effect_radius(&mut self, unit: u64, index: usize) -> f32;
    fn affecting_removed_from(&mut self, unit: u64, index: usize);
    fn affecting_checksum(&mut self, unit: u64, index: usize) -> i32;
    fn area_effect_checksum(&mut self, unit: u64, index: usize) -> i32;
    fn unit_stats_reset(&mut self, other: u64, series: i64);
    fn unit_stats_lower(&mut self, other: u64, series: i32);
    fn take_over_load(&mut self, unit: u64, other: u64);
    fn create_remains_unit(&mut self, unit: u64);
    fn ignore_target(&mut self, unit: u64, target: u64);
    fn target_ignored(&mut self, unit: u64, target: u64, check_location: bool) -> bool;
    fn capture_ignored(&mut self, unit: u64, target: u64, ignored: bool, check_location: bool);
    fn can_get_to(&mut self, unit: u64, tile: (i64, i64)) -> bool;
    fn tile_continent_non_space(&mut self, x: i64, y: i64) -> u16;
    #[cfg(test)]
    fn continent_id(&mut self, x: i64, y: i64) -> u16;
    /// None if no resource was held. Otherwise return the waiting worker, or zero.
    fn release_gatherer(&mut self, unit: u64) -> Option<u64>;
    fn append_goal_copy(&mut self, unit: u64, entry: crate::units::goals::QueueEntry);
    fn queue_goal(&mut self, unit: u64, entry: (u64, i64));
    fn next_waypoint_point(&mut self, unit: u64, point: &mut [f32; 4]);
    fn set_goal(&mut self, unit: u64, goal: u64, options: (bool, i64));
    fn flee_goal(&mut self, unit: u64, point: &mut [f32; 4]);
    fn new_location_goal(&mut self, point: [f32; 2]) -> u64;
    fn ground_target(&mut self, target: u64, vertical: bool) -> f32;
    fn goal_replace(&mut self, unit: u64, goal: u64, replacement: (u64, u64));
    fn goal_checksum(&mut self, unit: u64, slot: (usize, usize)) -> i32;
    fn move_sight_circle(&mut self, unit: u64, path: &mut [f32; 4]);
    fn show_on_minimap(&mut self, unit: u64);
    fn start_gathering(&mut self, unit: u64, resource: u64);
    fn unload_buttons(&mut self, unit: u64);
    fn load_buttons(&mut self, unit: u64);
    fn part_load_buttons(&mut self, part: u64);
    fn set_animation_model(&mut self, unit: u64, frame: u32);
    fn set_part_model(&mut self, unit: u64, graphic_part: (u64, i64), frame: u32, paused: bool);
    fn model_sound1(&mut self, graphic: &AnimationModel, part: i64) -> u64;
    fn model_sound2(&mut self, graphic: &AnimationModel, part: i64) -> u64;
    fn set_foundation_model(&mut self, unit: u64);
    fn set_graphic_model(&mut self, unit: u64, graphic: u64);

    fn clear_effects(&mut self, unit: u64, list: crate::tech::area_effect::UnitEffectList);
    fn set_height_at_point(&mut self, unit: u64, point: [f32; 3]);
    fn start_fanaticism(&mut self, unit: u64);
    fn initialize_collision(&mut self, unit: u64, class: u64);

    fn world_can_reach(&mut self, unit: u64, target: u64) -> bool;
    fn world_bordering(&mut self, unit: u64, target: u64) -> bool;

    fn has_camouflage(&mut self, unit: u64) -> bool;
    fn camouflage_set(&mut self, unit: u64) -> u64;

    fn model(&mut self, unit: u64) -> AnimationModel;
    fn has_insurance(&mut self, unit: u64) -> bool;
    fn has_paratroopers(&mut self, unit: u64) -> bool;
    fn camouflage_timing2(&mut self, unit: u64) -> u32;
    fn camouflage_timing(&mut self, unit: u64) -> u32;
    fn reset_statistics(&mut self, unit: u64, series: i64);
    fn lower_statistics(&mut self, unit: u64, series: i32);
    fn notice_if_selected(&mut self, unit: u64, passenger: u64);
    fn post_unload_technology(&mut self, unit: u64);
    fn post_load_technology(&mut self, unit: u64, technology: i64);
    #[cfg(test)]
    fn continent_category(&mut self, unit: u64, continent: u64) -> u8;
    #[cfg(test)]
    fn continent_by_id(&mut self, unit: u64, continent: u16) -> u64;
    fn fanaticism_cost(&mut self, unit: u64) -> f32;
    fn reload_range(&mut self, unit: u64) -> (f32, f32);
    fn unload_failed_text(&mut self, unit: u64) -> i32;
    fn capture_ignore(&mut self, unit: u64, target: u64);
    fn continent_non_space(&mut self, unit: u64) -> u16;
    #[cfg(test)]
    fn continent_at(&mut self, unit: u64, other: u64) -> u64;
    #[cfg(test)]
    fn map_size(&mut self, unit: u64, axis: i64) -> u32;
    fn is_space_map(&mut self, unit: u64) -> bool;
    fn add_event(&mut self, unit: u64, event: i32);
    fn goal_queue_clear(&mut self, unit: u64, index: usize);
    fn queue_pop_front_goal(&mut self, unit: u64, index: usize);
    fn waypoint_count(&mut self, unit: u64) -> usize;
    fn attack_goal_of(&mut self, unit: u64, other: u64) -> u64;
    fn attack_target_is_this(&mut self, unit: u64, attack: u64) -> bool;
    fn ground_goal_of(&mut self, unit: u64, other: u64) -> u64;
    fn gather_goal(&mut self, unit: u64) -> u64;
    fn find_gather_spot(&mut self, unit: u64, goal: u64) -> bool;
    fn set_unload_transport(&mut self, unit: u64, goal: u64);
    fn goal_clone(&mut self, unit: u64, goal: u64) -> u64;
    fn goal_suits(&mut self, unit: u64, goal: u64) -> bool;
    fn goal_start(&mut self, unit: u64, goal: u64);
    fn abandon_goal(&mut self, unit: u64, index: usize);
    fn queue_abandon_front(&mut self, unit: u64, index: usize);
    fn sight_ready(&mut self, unit: u64) -> bool;
    fn install_area_effect(&mut self, unit: u64, template: AreaTemplate);
    fn unit_model_parts(&mut self, unit: u64, other: u64) -> usize;
    fn graphic_num_parts(&mut self, unit: u64, other: &AnimationModel) -> usize;
}

/// Resolve the current UI registration at delivery time, after any intervening
/// payment or technology changes, against the queue owner's world.
pub struct ProductionNotice {
    #[cfg(not(test))]
    owner: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
}

impl ProductionNotice {
    pub(super) fn for_world(_world: &crate::World) -> Self {
        Self {
            #[cfg(not(test))]
            owner: _world.shared.clone(),
        }
    }
    #[cfg(test)]
    pub(super) fn recorded() -> Self {
        Self {}
    }
}

#[cfg(not(test))]
struct ProductionEdit(Field);

#[cfg(not(test))]
impl crate::units::dop_records::RecordUpdate for ProductionEdit {
    type Output = ProductionNotice;
    fn apply(self, world: &mut crate::World, unit: u64) -> Self::Output {
        Change::Field(self.0).apply(world, unit);
        ProductionNotice::for_world(world)
    }
}

pub trait CuHost: UnitProperties + UnitServices + UnitActions + crate::units::tech_cases::ResearchHost {
    fn production_edit(&mut self, unit: u64, edit: Field) -> ProductionNotice {
        #[cfg(not(test))]
        {
            use crate::units::dop_records::RecordUpdate;
            ProductionEdit(edit).commit(unit)
        }
        #[cfg(test)]
        {
            self.write_record(unit, Change::Field(edit));
            ProductionNotice::recorded()
        }
    }

    #[cfg(not(test))]
    fn post_jit(&mut self, notice: ProductionNotice) {
        if let Some(ui) = notice.owner.ui.current() {
            ui.refresh_group();
        }
    }
    #[cfg(test)]
    fn post_jit(&mut self, _: ProductionNotice) {}

    fn affecting_template(
        &mut self,
        records: &crate::tech::area_records::AreaRecords,
        effect: crate::ids::AreaEffectHandle,
    ) -> (i32, Option<crate::ids::AreaGraphicHandle>) {
        records.affecting_template(effect)
    }

    #[cfg(not(test))]
    fn cancel_paths(&mut self, unit: u64) {
        crate::units::waypoints::cancel_paths(unit);
    }

    #[cfg(test)]
    fn cancel_paths(&mut self, _unit: u64) {}

    fn affecting_effects(&mut self, unit: u64) -> Option<crate::tech::area_records::AreaLinks> {
        let list = crate::tech::area_effect::UnitEffectList::Affecting;
        #[cfg(not(test))]
        {
            self.read_record(unit, list)
        }
        #[cfg(test)]
        {
            super::player_units::UnitQuery::Unit(unit)
                .read(|w, handle| crate::tech::area_records::AreaLinks::capture(w, handle, list))?
        }
    }

    #[cfg(test)]
    fn effect_origin(&mut self, _unit: u64) -> Option<[f32; 2]> {
        None
    }

    /// Finish the local edit before invoking any goal destructor. If an earlier
    /// callback populated excess queues, remove them last-first, one at a time.
    #[cfg(not(test))]
    fn update_life(&mut self, unit: u64, change: crate::units::cu_life::LifeUpdate) {
        let pending = crate::units::step::UnitStep::live(unit, |step| {
            let id = step.key?;
            let u = step.world.units_mut().get_mut(id)?;
            Some((id, change.apply_to_unit(u)))
        });
        if let Some((id, cleanup)) = pending {
            cleanup.release(unit, id, false);
        }
    }

    #[cfg(test)]
    fn update_life(&mut self, _unit: u64, _change: crate::units::cu_life::LifeUpdate) {}

    #[cfg(not(test))]
    fn begin_copy(&mut self, unit: u64, source: u64) -> Option<u64> {
        crate::units::step::UnitStep::live(unit, |step| step.begin_copy(source))
    }

    #[cfg(test)]
    fn begin_copy(&mut self, _unit: u64, _source: u64) -> Option<u64> {
        panic!("unexpected complex unit copy")
    }

    fn copy_movement(&mut self, handles: [u64; 2]) -> crate::units::cu_life::PassengerTransfer {
        #[cfg(not(test))]
        {
            crate::units::step::UnitStep::live(handles[0], |step| step.copy_movement(handles[1]))
        }
        #[cfg(test)]
        {
            self.copy_step(handles, crate::units::cu_life::CopyStep::Movement);
            Default::default()
        }
    }

    #[cfg(test)]
    fn copy_step(&mut self, _handles: [u64; 2], _step: crate::units::cu_life::CopyStep) {}

    /// The random draw has completed. Borrow the class and upgrade together,
    /// then release the world before calling the land-building predicate.
    #[cfg(not(test))]
    fn reset_defaults(&mut self, unit: u64, has_stats: bool) -> crate::units::unit_bulk::EeUnitsComplexResetIn {
        crate::units::host_fwd::with_unit_and_class(unit, |world, record, class| {
            let stats =
                if has_stats { world.upgrade(crate::ids::StatsHandle::opt_u64(record.unit.mStats)) } else { None };
            crate::units::unit_bulk::EeUnitsComplexResetIn {
                reload_time: stats.map_or(0, |s| s.fields.mReloadTime),
                power_regeneration: stats.map_or(0, |s| s.fields.mPowerRegeneration),
                garrison_count: class.map_or(0, |c| c.fields.mInitialGarrisonCount),
                cloakable: class.is_some_and(|c| c.fields.mIsCloakable),
                ..Default::default()
            }
        })
        .unwrap_or_default()
    }

    #[cfg(test)]
    fn reset_defaults(&mut self, _unit: u64, _has_stats: bool) -> crate::units::unit_bulk::EeUnitsComplexResetIn {
        Default::default()
    }

    #[cfg(not(test))]
    fn graphic_components(&mut self, graphic: &AnimationModel) -> crate::units::cu_life::GraphicComponents {
        graphic.assets.graphics.components(graphic.handle)
    }

    #[cfg(test)]
    fn graphic_components(&mut self, _graphic: &AnimationModel) -> crate::units::cu_life::GraphicComponents {
        Default::default()
    }

    /// The tile list in traversal order, detached before the first unit callback.
    fn snapshot_units(&mut self, _tile: u64) -> Vec<u64> {
        Vec::new()
    }

    #[cfg(test)]
    fn record(
        &mut self,
        op: crate::units::cu_records::Trace,
        unit: u64,
        a: u64,
        b: i64,
        c: i64,
        f: &mut [f32; 4],
    ) -> i64;
    /// Inactive classes still step while dying. Resolve replacement state
    /// under the same borrow as the activation, before statistics callbacks.
    fn death_activity(&mut self, unit: u64) -> Option<i32> {
        #[cfg(not(test))]
        {
            super::step::UnitStep::live(unit, |step| {
                if Query::Class(ClassField::Inactive).get(step.world, unit) != 0 {
                    crate::app::active_ffi::queue_unit_in(step.world, unit, true);
                }
                DeathSwap(None).resolve(step.world, unit)
            })
        }
        #[cfg(test)]
        {
            if self.read_record(unit, Query::Class(ClassField::Inactive)) != 0 {
                self.record(crate::units::cu_records::Trace::Activate, unit, 0, 0, 0, &mut [0.; 4]);
            }
            self.read_record(unit, DeathSwap(None))
        }
    }

    /// Placement can reenter the unit code. Only the first cargo part
    /// changes its step membership, using its post-placement tile.
    fn unloaded_activity(&mut self, _unit: u64, cargo: u64) {
        #[cfg(not(test))]
        super::step::UnitStep::live(cargo, |step| {
            if Query::PreviousPart.get(step.world, cargo) == 0 {
                let on_map = Query::TileX.get(step.world, cargo) as i32 != -10000;
                crate::app::active_ffi::queue_unit_in(step.world, cargo, on_map);
            }
        });
        #[cfg(test)]
        if self.read_peer(_unit, cargo, Query::PreviousPart) == 0 {
            use crate::units::cu_records::Trace;
            let event = if self.read_peer(_unit, cargo, Query::TileX) as i32 != -10000 {
                Trace::ActivateUnit
            } else {
                Trace::DeactivateUnit
            };
            self.record(event, _unit, cargo, 0, 0, &mut [0.; 4]);
        }
    }

    /// The move away must finish before deactivating this part and
    /// following the next link, which can change during the move.
    fn suspend_part(&mut self, _unit: u64, part: u64) -> u64 {
        self.part_set_away(part);
        #[cfg(not(test))]
        {
            super::step::UnitStep::live(part, |step| {
                crate::app::active_ffi::queue_unit_in(step.world, part, false);
                Query::NextPart.get(step.world, part) as u64
            })
        }
        #[cfg(test)]
        {
            self.record(crate::units::cu_records::Trace::DeactivateUnit, _unit, part, 0, 0, &mut [0.; 4]);
            self.read_peer(_unit, part, Query::NextPart) as u64
        }
    }

    fn read_record<Q: RecordQuery>(&mut self, unit: u64, query: Q) -> Q::Value {
        #[cfg(not(test))]
        {
            query.live(unit)
        }
        #[cfg(test)]
        {
            query.recorded(None, |key, a, b| self.record(key, unit, a, b, 0, &mut [0.0; 4]))
        }
    }
    fn read_peer<Q: RecordQuery>(&mut self, _unit: u64, peer: u64, query: Q) -> Q::Value {
        #[cfg(not(test))]
        {
            query.live(peer)
        }
        #[cfg(test)]
        {
            query.recorded(Some(peer), |key, a, b| self.record(key, _unit, a, b, 0, &mut [0.0; 4]))
        }
    }
    #[cfg(not(test))]
    fn write_record(&mut self, unit: u64, change: Change) -> bool {
        super::step::UnitStep::live(unit, |mut step| step.change(change))
    }
    #[cfg(test)]
    fn write_record(&mut self, unit: u64, change: Change) -> bool {
        use crate::units::cu_records::Trace;
        let (key, a, b, c) = change.trace(None);
        let result = self.record(key, unit, a, b, c, &mut [0.0; 4]) != 0;
        if matches!(key, Trace::SetPatrolGroup) && a != 0 {
            self.record(Trace::PatrolReference, unit, a, 0, 0, &mut [0.0; 4]);
        }
        result
    }

    /// Store a fixed group of changes with no intervening callbacks.
    /// Recording fixtures must still observe every write in order.
    fn write_records<const N: usize>(&mut self, unit: u64, changes: [Change; N]) {
        #[cfg(not(test))]
        super::step::UnitStep::live(unit, |mut step| {
            for change in changes {
                step.change(change);
            }
        });
        #[cfg(test)]
        for change in changes {
            self.write_record(unit, change);
        }
    }

    #[cfg(not(test))]
    fn write_peer(&mut self, _unit: u64, peer: u64, change: Change) {
        super::step::UnitStep::live(peer, |mut step| step.change(change));
    }
    #[cfg(test)]
    fn write_peer(&mut self, unit: u64, peer: u64, change: Change) {
        let (key, a, b, c) = change.trace(Some(peer));
        self.record(key, unit, a, b, c, &mut [0.0; 4]);
    }

    #[cfg(test)]
    fn take_contacts(&mut self, _unit: u64) -> Vec<u64> {
        Vec::new()
    }

    #[cfg(test)]
    fn shuffle_tiles(&mut self, unit: u64, tiles: &mut [[i32; 2]]) {
        self.record(
            crate::units::cu_records::Trace::ScratchTilesShuffle,
            unit,
            0,
            tiles.len() as i64,
            0,
            &mut [0.0; 4],
        );
    }

    #[cfg(not(test))]
    fn insurance_notice(&mut self, unit: u64, player: u64, _text: &[u8]);
    #[cfg(test)]
    fn insurance_notice(&mut self, unit: u64, player: u64, _text: &[u8]) {
        use crate::units::cu_records::Trace;
        self.record(Trace::SInsuranceChatLine, unit, player, 0, 0, &mut [0.0; 4]);
        let sound = self.record(Trace::InsuranceSound, unit, 0, 0, 0, &mut [0.0; 4]) as u64;
        if sound != 0 {
            self.record(Trace::PlayAtVolume, unit, sound, 0, 0, &mut [0.0; 4]);
        }
    }

    /// `unit->mPhysicalModel.SetLocation(*m)`.
    #[cfg(not(test))]
    fn pm_set_location(&mut self, unit: u64, m: &[[f32; 4]; 4]);
    #[cfg(test)]
    fn pm_set_location(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
        self.record(
            crate::units::cu_records::Trace::TPmSetLocation,
            unit,
            std::ptr::from_ref(m) as usize as u64,
            0,
            0,
            &mut [0.0; 4],
        );
    }

    /// `target->SetTransformation(*m, true)`.
    #[cfg(not(test))]
    fn set_unit_transformation(&mut self, unit: u64, target: u64, m: &[[f32; 4]; 4]);
    #[cfg(test)]
    fn set_unit_transformation(&mut self, unit: u64, target: u64, m: &[[f32; 4]; 4]) {
        self.record(
            crate::units::cu_records::Trace::UnitSetTransformation,
            unit,
            target,
            std::ptr::from_ref(m) as usize as i64,
            0,
            &mut [0.0; 4],
        );
    }

    /// `EEGetBallisticPitch(unit, unit->mStats, from, to, &pitch) != 0`.
    #[cfg(not(test))]
    fn ballistic_pitch(&mut self, unit: u64, from: [f32; 3], to: [f32; 3]) -> bool;
    #[cfg(test)]
    fn ballistic_pitch(&mut self, unit: u64, from: [f32; 3], to: [f32; 3]) -> bool {
        let points = [from, to];
        self.record(
            crate::units::cu_records::Trace::BallisticPitch,
            unit,
            0,
            0,
            points.as_ptr() as usize as i64,
            &mut [0.0; 4],
        ) != 0
    }

    /// `EELineBlockedAt(unit->mTileX, unit->mTileY, x, y, ...)`.
    #[cfg(not(test))]
    fn line_blocked(&mut self, unit: u64, x: i64, y: i64) -> bool;
    #[cfg(test)]
    fn line_blocked(&mut self, unit: u64, x: i64, y: i64) -> bool {
        let mut out = [0u64; 2];
        self.record(
            crate::units::cu_records::Trace::LineBlocked,
            unit,
            out.as_mut_ptr() as usize as u64,
            x,
            y,
            &mut [0.0; 4],
        ) != 0
    }

    /// `unit->UnloadCargoAt(index, *location)`.
    #[cfg(not(test))]
    fn unload_cargo_at(&mut self, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64;
    #[cfg(test)]
    fn unload_cargo_at(&mut self, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64 {
        self.record(
            crate::units::cu_records::Trace::UnloadCargoAt,
            unit,
            std::ptr::from_ref(location) as usize as u64,
            index,
            0,
            &mut [0.0; 4],
        ) as u64
    }

    /// `unit->UnloadCargoAt(index, *location)` from `UnloadCargoByID`.
    #[cfg(not(test))]
    fn unload_cargo_at_index(&mut self, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64;
    #[cfg(test)]
    fn unload_cargo_at_index(&mut self, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64 {
        self.record(
            crate::units::cu_records::Trace::UnloadCargoAtIndex,
            unit,
            std::ptr::from_ref(location) as usize as u64,
            index,
            0,
            &mut [0.0; 4],
        ) as u64
    }

    /// `EEIsLineToUnitBlocked(units[1], units[0], ...)`.
    #[cfg(not(test))]
    fn line_from_blocked(&mut self, units: [u64; 2]) -> bool;
    #[cfg(test)]
    fn line_from_blocked(&mut self, units: [u64; 2]) -> bool {
        let mut out = [0u64; 2];
        self.record(
            crate::units::cu_records::Trace::LineFromBlocked,
            units[0],
            units[1],
            out.as_mut_ptr() as usize as i64,
            0,
            &mut [0.0; 4],
        ) != 0
    }

    /// `square_ring` or `ring_corners` around `unit`'s footprint.
    #[cfg(not(test))]
    fn scratch_ring(&mut self, unit: u64, corners: bool, out: &mut Vec<crate::units::uu_tiles::Tile>);
    #[cfg(test)]
    fn scratch_ring(&mut self, unit: u64, corners: bool, out: &mut Vec<crate::units::uu_tiles::Tile>) {
        let op = if corners {
            crate::units::cu_records::Trace::ScratchRingCorners
        } else {
            crate::units::cu_records::Trace::ScratchSquareRing
        };
        self.record(op, unit, 0, std::ptr::from_mut(out) as usize as i64, 0, &mut [0.0; 4]);
    }
}

/// A policy covers only members of its unit set. A farm must also be built.
/// Copy the amount before paying, since the refund can reenter the simulation.
#[derive(Clone, Copy)]
struct Insurance;

impl Insurance {
    const POWER: i32 = crate::tech_consts::EECivPowerID::kCivPowerInsurance as i32;

    fn coverage(power: &crate::tech::civ::EeTechCivPower, mut query: impl FnMut(Query) -> i64) -> Option<f32> {
        (query(Query::InUnitSet(power.mUnitSet as u32)) != 0
            && (query(Query::Class(ClassField::UnitType)) != UNIT_TYPE_FARM || query(Query::Built) != 0))
            .then_some(power.mAmount)
    }
}

impl RecordQuery for Insurance {
    type Value = Option<f32>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let power = world.tech().civ.power(Self::POWER)?;
        Self::coverage(power, |q| q.get(world, unit))
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        if read(crate::units::cu_records::Trace::GetInsurance, 0, 0) == 0 {
            return None;
        }
        Self::coverage(&Default::default(), |q| q.recorded(peer, &mut read))
    }
}

#[cfg(test)]
fn bits(value: f32) -> i64 {
    i64::from(value.to_bits())
}

/// `UMFloor`: the nearest integer (`lrintf`), one lower when that is above `value` (compared as a float)
fn floor(value: f32) -> i32 {
    let rounded = ee_base::math::um::lrintf(value);
    if rounded as f32 > value {
        rounded.wrapping_sub(1)
    } else {
        rounded
    }
}

/// A spawn can run scripts, so resolve the two choices independently.
#[derive(Clone, Copy)]
enum DeathObject {
    Spawn,
    Remains,
}

impl DeathObject {
    fn eligible(self, mut read: impl FnMut(Query) -> i64) -> bool {
        let class_ok = match self {
            Self::Spawn => read(Query::Class(ClassField::HasDeathSpawn)) != 0,
            Self::Remains => {
                read(Query::Class(ClassField::HasRemains)) != 0 && read(Query::Class(ClassField::IsProjectile)) == 0
            }
        };
        class_ok && read(Query::WorldClearing) == 0
    }
}
impl RecordQuery for DeathObject {
    type Value = bool;
    fn resolve(self, world: &crate::World, unit: u64) -> bool {
        self.eligible(|q| q.get(world, unit)) && !world.shared.camera.free()
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> bool {
        self.eligible(|q| q.recorded(peer, &mut read)) && read(crate::units::cu_records::Trace::FreeCamera, 0, 0) == 0
    }
}

/// `Kill(killed, keep_research, other)`: the dying unit's world released (the statistics, the insurance, its
/// references, cargo, holder, paths, air traffic, parts, death and remains units, goals and effects), then
/// `EEUnit::Kill`.
pub fn kill<H: CuHost + ?Sized>(h: &mut H, unit: u64, killed: bool, keep_research: bool, other: bool) {
    let suppress = keep_research || other;
    if h.read_record(unit, Query::HitPoints) == 0 {
        return;
    }
    h.unit_taken(unit, suppress);
    if killed && h.read_record(unit, Query::WorldClearing) == 0 {
        let set = h.read_record(unit, Query::UnitSet(0x92)) as u64;
        if set != 0 && h.read_record(unit, Query::SetHasType(set)) != 0 {
            let mut i: u32 = 0;
            while i64::from(i as u16) < h.read_record(unit, Query::NumPlayers) {
                let player = h.read_record(unit, Query::PlayerAt(i as u16)) as u64;
                if player != 0 && h.read_record(unit, Query::EnemyState(player)) == 1 {
                    h.update_free_unit_power(unit, player);
                }
                i = i.wrapping_add(1);
            }
        }
    }
    let mut refund = true;
    if let Some(state) = h.death_activity(unit) {
        let special = (5..=8).contains(&state);
        if state != 1 {
            if killed || special {
                if h.read_record(unit, Query::Class(ClassField::UnitType)) != UNIT_TYPE_PATH_POINT && !special {
                    let category = h.read_record(unit, Query::Class(ClassField::Category));
                    let series = if BUILDING_CATEGORIES.contains(&category) { 1 } else { 4 };
                    h.reset_statistics(unit, series);
                }
                let series = h.add_dead_statistic(unit);
                if series != 0 {
                    h.lower_statistics(unit, series);
                }
            } else {
                refund = false;
            }
        }
    }
    if refund && killed && !suppress && h.has_insurance(unit) {
        if let Some(amount) = h.read_record(unit, Insurance) {
            h.pay_insurance(unit, amount);
        }
    }
    let attacker = h.read_record(unit, Query::LastAttacker) as u64;
    if attacker != 0 {
        h.dereference(unit, attacker);
    }
    h.write_record(unit, Change::Link(Link::LastAttacker, 0));
    let owner = h.read_record(unit, Query::Owner) as u64;
    if owner != 0 {
        h.dereference(unit, owner);
    }
    h.write_record(unit, Change::Link(Link::Owner, 0));
    h.update_jit(unit);
    crate::units::cu_world::clear_contacts(h, unit);
    h.kill_cargo(unit);
    h.write_record(unit, Change::Field(Field::ClearGarrison));
    if h.read_record(unit, Query::Holder) != 0 {
        h.holder_release(unit);
        let holder = h.read_record(unit, Query::Holder) as u64;
        if holder != 0 {
            h.dereference(unit, holder);
        }
        h.write_record(unit, Change::Link(Link::Holder, 0));
    } else {
        crate::units::cu_world::release_held_units(h, unit);
    }
    h.cancel_paths(unit);
    h.drop_path(unit);
    let traffic = h.read_record(unit, Query::Class(ClassField::AirTrafficType));
    if traffic != 0 {
        if h.is_air_base(unit) {
            h.atc_remove_airport(unit, traffic);
        } else {
            h.atc_remove_cargo(unit, traffic);
        }
    }
    h.write_record(unit, Change::Field(Field::ClearCollision));
    h.start_action(unit, if killed { 6000 } else { 6003 });
    h.action_changed(unit);
    let next = h.read_record(unit, Query::NextPart) as u64;
    if next != 0 {
        h.kill_part(next, killed);
    }
    if !suppress {
        if h.read_record(unit, DeathObject::Spawn) {
            h.create_death_unit(unit);
        }
        if h.read_record(unit, DeathObject::Remains) {
            h.create_remains_unit(unit);
        }
    }
    if h.read_record(unit, Query::Container) != 0 {
        h.release_container(unit);
    }
    h.clear_gathered_resource(unit);
    crate::units::cu_world::set_blocking_unit(h, unit, 0);
    crate::units::cu_world::set_last_resource(h, unit, 0);
    if !keep_research {
        h.cancel_queued_production(unit);
    }
    clear_goal_queues(h, unit);
    h.keep_strongest(unit);
    h.clear_effects(unit, crate::tech::area_effect::UnitEffectList::Affecting);

    h.clear_effects(unit, crate::tech::area_effect::UnitEffectList::Generated);

    h.release_conversion_effect(unit);
    h.release_heal_effect(unit);
    h.write_record(unit, Change::Field(Field::Tinted(false)));
    h.release_fire_effect(unit);
    h.write_records(unit, [Change::Field(Field::ClearGoal), Change::Field(Field::ClearActiveGoal)]);
    let flags = i64::from(killed) | i64::from(keep_research) << 1 | i64::from(other) << 2;
    h.unit_kill(unit, flags);
}

/// `for (i = 0; i < mGoalQueues.size(); i++) ClearGoalQueue(i)` (the size asked each pass)
fn clear_goal_queues<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let mut i = 0;
    while i < h.goal_queue_count(unit) {
        h.clear_goal_queue(unit, i);
        i += 1;
    }
}

/// A pointer member's `if (m) m->Dereference(); m = NULL;`.
fn release<H: CuHost + ?Sized>(h: &mut H, unit: u64, get: Query, clear: Link) {
    let object = h.read_record(unit, get) as u64;
    if object != 0 {
        h.dereference(unit, object);
    }
    h.write_record(unit, Change::Link(clear, 0));
}

/// A pointer member's `if (m) { m->Dereference(); m = NULL; }`.
fn release_set<H: CuHost + ?Sized>(h: &mut H, unit: u64, get: Query, clear: Link) {
    let object = h.read_record(unit, get) as u64;
    if object != 0 {
        h.dereference(unit, object);
        h.write_record(unit, Change::Link(clear, 0));
    }
}

/// `Invalidate()`: the unit removed from play (its path, goals, queues, sound and every unit reference it holds),
/// then `EEUnit::Remove` and the class's buttons.
pub fn invalidate<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    if h.read_record(unit, Query::Research) != TECH_NONE {
        h.play_effect(unit, 100000);
    }
    h.drop_path(unit);
    h.stop_sound(unit, false);
    if h.read_record(unit, Query::Sound) != 0 {
        h.dereference_sound(unit);
    }
    h.write_record(unit, Change::Field(Field::Sound(None)));
    clear_goal_queues(h, unit);
    let mut j: i64 = 0;
    while j < h.read_record(unit, Query::TargetCount) {
        h.build_target_dereference(unit, j);
        j += 1;
    }
    h.write_record(unit, Change::Field(Field::ClearBuildTargets));
    release(h, unit, Query::Owner, Link::Owner);
    release(h, unit, Query::LastAttacker, Link::LastAttacker);
    let group = h.read_record(unit, Query::PatrolGroup) as u64;
    if group != 0 {
        h.patrol_remove(unit, group);
        // Removal may have changed the unit's route through a callback.
        let remaining = h.read_record(unit, Query::PatrolGroup) as u64;
        if remaining != 0 {
            h.patrol_dereference(unit, remaining);
            h.write_record(unit, Change::PatrolGroup(0));
        }
    }
    release_set(h, unit, Query::PreviousPart, Link::PreviousPart);
    release_set(h, unit, Query::NextPart, Link::NextPart);
    release_set(h, unit, Query::HomeBase, Link::HomeBase);
    release_set(h, unit, Query::Container, Link::Container);
    release_set(h, unit, Query::Mine, Link::Mine);
    release(h, unit, Query::Owner, Link::Owner);
    release(h, unit, Query::LastAttacker, Link::LastAttacker);
    crate::units::cu_world::clear_contacts(h, unit);
    h.write_records(unit, [Change::Field(Field::ClearActiveGoal), Change::Field(Field::ClearGoal)]);
    if h.read_record(unit, Query::Holder) != 0 {
        h.holder_release(unit);
        h.clear_holder(unit);
    } else {
        crate::units::cu_world::release_held_units(h, unit);
    }
    h.write_record(unit, Change::Field(Field::ClearIgnored));
    if h.read_record(unit, Query::Sound) != 0 {
        h.stop_sound(unit, false);
        h.release_sound(unit);
    }
    h.unit_remove(unit);
    if !h.is_land_building(unit)
        || h.read_record(unit, Query::Built) != 0
        || (h.read_record(unit, RemovingWorld) && h.read_record(unit, Query::Foundation) != 0)
    {
        h.unload_buttons(unit);
    }
    h.write_record(unit, Change::Field(Field::Foundation(false)));
}

#[derive(Clone, Copy)]
struct RemovingWorld;

impl RecordQuery for RemovingWorld {
    type Value = bool;
    fn resolve(self, world: &crate::World, unit: u64) -> bool {
        Query::WorldClearing.resolve(world, unit) != 0 || world.shared.shutting_down()
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> bool {
        Query::WorldClearing.recorded(peer, &mut read) != 0
            || read(crate::units::cu_records::Trace::ShuttingDown, 0, 0) != 0
    }
}

#[derive(Clone, Copy)]
struct CitizenChoice(i32);

impl RecordQuery for CitizenChoice {
    type Value = Option<super::cu_records::PendingDraw>;

    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let class = Query::LookupClass(self.0).get(world, unit) as u64;
        (Query::SelectedClass(class, ClassField::UnsignedType).get(world, unit) == UNIT_TYPE_CITIZEN)
            .then(|| super::cu_records::PendingDraw::Stream(world.shared.random.clone()))
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(super::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        use super::cu_records::{PendingDraw, Trace};
        let class = Query::LookupClass(self.0).recorded(peer, &mut read) as u64;
        let kind = Query::SelectedClass(class, ClassField::UnsignedType).recorded(peer, &mut read);
        (kind == UNIT_TYPE_CITIZEN).then(|| PendingDraw::Recorded(f32::from_bits(read(Trace::Random, 0, 0) as u32)))
    }
}

/// `StartProduction()`: the build queue's first available entry started (its effect, the production time, the
/// JIT notice); unavailable entries are dropped and refunded.
pub fn start_production<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let mut time_scale: f32 = 1.0;
    loop {
        if h.read_record(unit, Query::Built) == 0 {
            return;
        }
        let mut technology = h.read_record(unit, Query::Technology(0));
        let flags = h.read_record(unit, Query::FrontFlag);
        let mut node = h.research_node(unit, technology);
        if h.node_available(unit, node) {
            let mut allowed = h.can_produce(unit, technology);
            if !allowed {
                return;
            }
            if h.node_makes_unit(unit, node) {
                let kind = h.node_unit_class(unit, node);
                let class = h.read_record(unit, Query::LookupClass(kind as i32)) as u64;
                time_scale = h.build_time_scale(unit, kind);
                if h.class_is_aircraft(unit, std::num::NonZeroU64::new(class)) {
                    let weight = h.read_record(unit, Query::SelectedClass(class, ClassField::Weight)) as i32;
                    allowed = weight <= h.read_record(unit, Query::AtcCargoRoom(class)) as i32;
                }
            }
            if !allowed {
                return;
            }
            if h.node_makes_unit(unit, node) {
                let kind = h.node_unit_class(unit, node);
                if h.read_record(unit, CitizenChoice(kind as i32)).is_some_and(|draw| draw.generate() >= 0.5) {
                    let other = h.read_record(unit, Query::LookupClass(UNIT_TYPE_FEMALE_CITIZEN as i32)) as u64;
                    if other != 0 {
                        let female = h.read_record(unit, Query::SelectedClass(other, ClassField::Technology));
                        if h.research_node(unit, female) != 0 {
                            let female = h.read_record(unit, Query::SelectedClass(other, ClassField::Technology));
                            let available = h.research_node(unit, female);
                            if h.node_available(unit, available) {
                                technology = h.read_record(unit, Query::SelectedClass(other, ClassField::Technology));
                            }
                        }
                    }
                }
            }
            h.play_effect(unit, technology);
            let time = if h.read_record(unit, Query::InstantBuild) == 0 {
                if flags & 1 == 0 || !h.node_makes_unit(unit, node) {
                    let build = h.node_build_time(unit, node);
                    ee_base::math::um::lrintf(build as f32 * time_scale)
                } else {
                    2
                }
            } else {
                1
            };
            let notice = h.production_edit(unit, Field::ProductionTime(time));
            if h.node_unit_class(unit, node) as i32 <= 0 {
                h.post_jit(notice);
            }
            h.write_record(unit, Change::Field(Field::RemoveProduction(0)));
            return;
        }
        while !h.node_available(unit, node) {
            // every dropped entry is refunded, the last one too
            let notice = h.production_edit(unit, Field::RemoveProduction(0));
            if h.node_unit_class(unit, node) as i32 <= 0 {
                h.post_jit(notice);
            }
            h.refund_technology(unit, node, 1.0);
            if h.read_record(unit, Query::QueueEmpty) != 0 {
                break;
            }
            let front = h.read_record(unit, Query::Technology(0));
            node = h.research_node(unit, front);
        }
        if h.read_record(unit, Query::QueueEmpty) != 0 {
            return;
        }
    }
}

// Clearing a foundation does not need a command stream. Walk the same part
// chain and retain the original player read and flag write for each part.
fn clear_built_parts<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let mut part = unit;
    loop {
        h.part_owner(unit, part);
        h.write_peer(unit, part, Change::Field(Field::Built(false)));
        part = h.read_peer(unit, part, Query::NextPart) as u64;
        if part == 0 {
            return;
        }
    }
}

/// The completion callback can replace a granary before its replant
/// command. Read the ID and retain the session's input owner afterwards.
#[derive(Clone, Copy)]
struct Granary;

struct Replant {
    id: u32,
    #[cfg(not(test))]
    source: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
}

impl RecordQuery for Granary {
    type Value = Replant;
    fn resolve(self, world: &crate::World, part: u64) -> Replant {
        Replant {
            id: Query::UnitId.get(world, part) as u32,
            #[cfg(not(test))]
            source: world.shared.clone(),
        }
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Replant {
        Replant { id: Query::UnitId.recorded(peer, read) as u32 }
    }
}

// A fresh completion can send local input before the next part is visited.
// Do not defer submission until the loop returns.
fn set_built_with<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    update_sight: bool,
    load_buttons: bool,
    mut replant: impl FnMut(&mut H, Replant),
) {
    let mut part = unit;
    loop {
        let player = h.part_owner(unit, part);
        if h.read_peer(unit, part, Query::Built) == 0 {
            if h.part_is_land_building(unit, part) && update_sight {
                h.part_sight_off(unit, part);
            }
            h.write_peer(unit, part, Change::Field(Field::Built(true)));
            if update_sight {
                h.part_sight_on(unit, part);
            }
            if player != 0 {
                let traffic = h.read_peer(unit, part, Query::Class(ClassField::AirTrafficType));
                if traffic != 0 {
                    h.part_atc_add_airport(part, (player, traffic));
                }
                h.part_unit_completed(part, player);
                let kind = h.read_peer(unit, part, Query::Class(ClassField::UnitType));
                if kind == UNIT_TYPE_GRANARY_IMPROVED || kind == UNIT_TYPE_GRANARY {
                    let order = h.read_record(part, Granary);
                    replant(h, order);
                }
            }
            if load_buttons {
                h.part_load_buttons(part);
            }
        } else {
            h.write_peer(unit, part, Change::Field(Field::Built(true)));
        }
        h.write_peer(unit, part, Change::Field(Field::Paid));
        part = h.read_peer(unit, part, Query::NextPart) as u64;
        if part == 0 {
            return;
        }
    }
}

/// `StartAction(action)`: a dying unit (not a land building) refuses any non-dying action; else the camouflage
/// and the class's action.
pub fn start_action<H: CuHost + ?Sized>(h: &mut H, unit: u64, action: i64) {
    if h.read_record(unit, Query::HasCommand) != 0 && !h.is_land_building(unit) {
        let current = h.command_type(unit);
        let wanted = action as u32;
        if (ACTION_DYING..=ACTION_KILL).contains(&current) && !(ACTION_DYING..=ACTION_KILL).contains(&wanted) {
            return;
        }
    }
    h.update_camouflage(unit, action);
    #[cfg(test)]
    {
        let command = h.resolve_action(unit, action as i32);
        h.edit_unit(unit, crate::units::uc_body::UnitEdit::Command(command));
    }
    #[cfg(not(test))]
    super::step::UnitStep::live(unit, |step| step.install_command(action as i32));
}

impl super::step::UnitStep<'_> {
    fn install_command(self, action: i32) {
        let Some(id) = self.key else { return };
        let command = self.world.units().get(id).and_then(|u| self.world.class(u.unit.mUnitClass?)).and_then(|class| {
            crate::ids::ActionHandle::from_u64(super::script::class_action(self.world, class, action))
        });
        if let Some(u) = self.world.units_mut().get_mut(id) {
            u.complex.mCommand = command;
        }
    }

    fn switch_part(self, part: i64, paused: bool) -> Option<bool> {
        let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else { return Some(false) };
        let cx = &mut unit.complex;
        if matches!(part, 2 | 0xd) && i64::from(cx.mAnimation) == part {
            return None;
        }
        cx.mAnimation = part as u32;
        if cx.mIsFoundation {
            cx.mAnimationTime = 0;
            cx.mIsAnimationPaused = paused;
        }
        Some(cx.mIsFoundation)
    }

    fn advance_animation(self, frame: i32) -> bool {
        let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else { return false };
        unit.complex.mNextFrame = frame;
        unit.complex.mSound.is_some()
    }
}

/// `SetAnimation(part, frame, paused)`: the animation and frame switched (not twice the same death or idle), the
/// sound stopped, the new frame's sound played.
pub fn set_animation<H: CuHost + ?Sized>(h: &mut H, unit: u64, part: i64, frame: i64, paused: bool) {
    let model = h.model(unit);
    let frame = if frame == -1 { i64::from(h.model_start_frame(&model, part)) } else { frame };
    #[cfg(test)]
    let foundation = {
        let animation = h.read_record(unit, Query::Animation);
        if matches!(part, 2 | 0xd) && part == animation {
            return;
        }
        h.write_record(unit, Change::Field(Field::Animation(part as u32)));
        let foundation = h.read_record(unit, Query::Foundation) != 0;
        if foundation {
            h.write_record(unit, Change::Field(Field::ClearAnimationTime));
            h.write_record(unit, Change::Field(Field::PauseAnimation(paused)));
        }
        foundation
    };
    #[cfg(not(test))]
    let Some(foundation) = super::step::UnitStep::live(unit, |step| step.switch_part(part, paused)) else {
        return;
    };
    if !foundation {
        h.set_part_model(unit, (model.handle, part), frame as u32, paused);
    }
    let next = if frame == i64::from(h.model_last_frame(&model, part)) {
        i64::from(h.model_start_frame(&model, part))
    } else {
        frame.wrapping_add(1)
    };
    #[cfg(test)]
    let has_sound = {
        h.edit_unit(unit, crate::units::uc_body::UnitEdit::NextFrame(next as i32));
        h.read_record(unit, Query::Sound) != 0
    };
    #[cfg(not(test))]
    let has_sound = super::step::UnitStep::live(unit, |step| step.advance_animation(next as i32));
    if has_sound {
        h.stop_sound(unit, true);
        h.release_sound(unit);
    }
    if paused {
        return;
    }
    let current = h.model_frame(unit);
    let sound = if current == h.model_sound1_frame(&model, part) {
        h.model_sound1(&model, part)
    } else if current == h.model_sound2_frame(&model, part) {
        h.model_sound2(&model, part)
    } else {
        return;
    };
    if sound == 0 {
        return;
    }
    let mut f = [0.0; 4];
    h.sound_parameters(unit, sound, &mut f);
    h.play_frame_sound(unit, sound, &mut f);
    if h.read_record(unit, Query::Sound) != 0 {
        h.dereference_sound(unit);
    }
}

/// `PayInsurance(fraction)`: the class's technology refunded to the player by `fraction`, its five resources'
/// insurance totals raised by what came back; the current player sees the emitter and a notice per resource
/// whose total grew (past 20, only when it passes one of the thresholds, the highest passed shown).
#[allow(clippy::needless_range_loop)] // the original's index loops over its two copies
pub fn pay_insurance<H: CuHost + ?Sized>(h: &mut H, unit: u64, fraction: f32) {
    let player = h.unit_player(unit);
    let node = h.class_tech_node(unit, player);
    if node == 0 {
        return;
    }
    let mut old_totals = [0i32; 5];
    let mut old_resources = [0i32; 5];
    for i in 0..5 {
        old_totals[i] = h.refund_total(player, i as i64);
    }
    for i in 0..5 {
        old_resources[i] = h.resource(player, i as i64 + 2);
    }
    h.refund_technology(unit, node, fraction);
    for i in 0..5 {
        let total = h.refund_total(player, i as i64);
        let resource = h.resource(player, i as i64 + 2);
        let value = total.wrapping_add(resource.wrapping_sub(old_resources[i]));
        h.set_refund_total(player, (i as i64, i64::from(value)));
    }
    let Some(player) = h.show_local_refund(unit) else { return };
    for resource in 2..7i64 {
        let k = (resource - 2) as usize;
        let value = h.refund_total(player, resource - 2);
        if value == old_totals[k] {
            continue;
        }
        let mut shown = value;
        if value >= 20 {
            let mut notify = false;
            for threshold in REFUND_THRESHOLDS {
                if old_totals[k] < threshold && threshold <= value {
                    notify = true;
                    shown = threshold;
                }
            }
            if !notify {
                continue;
            }
        }
        crate::units::cu_small::insurance_chat(h, unit, player, resource, i64::from(shown));
    }
}

/// `FindContacts()`: the living collidable units under the unit's footprint in the same layer (fliers with
/// fliers, the air category with itself, the same sea and space domains, no planet spaceship in space) become
/// mutual contacts.
pub fn find_contacts<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let size = h.read_record(unit, FloatField::InnerSphere);
    let mut radius = size;
    let flies = h.flies_over(unit, None);
    let air = h.read_record(unit, Query::SelectedClass(0, ClassField::AirCategory)) != 0;
    let x = h.location_x(unit);
    let y = h.location_y(unit);
    if size >= MINIMUM_FOOTPRINT {
        radius = size + size;
    }
    // `theRadius * 0.5` and `theRadius < 0.5` in double, stored back to the float
    radius = (f64::from(radius) * 0.5) as f32;
    if f64::from(radius) < 0.5 {
        radius = 0.5;
    }
    let (min_x, max_x) = (floor(x - radius), floor(x + radius));
    let (min_y, max_y) = (floor(y - radius), floor(y + radius));
    let domains = h.read_record(unit, Query::SelectedClass(0, ClassField::Domains));
    let category = h.read_record(unit, Query::SelectedClass(0, ClassField::Category));
    for tx in min_x..=max_x {
        for ty in min_y..=max_y {
            let tile = h.map_tile(i64::from(tx), i64::from(ty));
            if tile == 0 {
                continue;
            }
            for handle in h.snapshot_units(tile) {
                let other = h.complex_unit(unit, handle);
                if other == 0
                    || other == unit
                    || h.read_peer(unit, other, Query::CollisionFlag) == 0
                    || h.read_peer(unit, other, Query::HitPoints) <= 0
                    || h.other_is_foundation(unit, other)
                {
                    continue;
                }
                let class = h.read_peer(unit, other, Query::Class(ClassField::Handle)) as u64;
                let same_layer = flies == (h.flies_over(unit, std::num::NonZeroU64::new(class)))
                    && air == (h.read_record(unit, Query::SelectedClass(class, ClassField::AirCategory)) != 0)
                    && ((domains ^ h.read_record(unit, Query::SelectedClass(class, ClassField::Domains))) & 0xc) == 0
                    && !((domains & MOVEMENT_SPACE) != 0
                        && (category == CATEGORY_PLANET_SPACESHIP
                            || h.read_record(unit, Query::SelectedClass(class, ClassField::Category))
                                == CATEGORY_PLANET_SPACESHIP));
                if same_layer {
                    h.add_contact(unit, other);
                    h.add_contact(other, unit);
                }
            }
        }
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;

    /// the game's host (the other cu_* modules' extern functions use it too)
    #[derive(Default)]
    pub struct Game {}

    impl crate::units::cu_cargo::CuCargoHost for Game {
        fn find_placement(&mut self, p: &crate::units::cu_cargo::Placement, m: &mut [[f32; 4]; 4]) -> bool {
            let origin = [0.0f32; 3];
            crate::units::uu_ffi::ee_units_uu_find_placement(
                origin,
                p.unit,
                0,
                p.x,
                p.y,
                p.size,
                p.rings,
                u8::from(p.corners),
                u8::from(p.include_center),
                u8::from(p.face_point),
                u8::from(p.linked),
                m,
                0,
            ) != 0
        }
    }

    impl CuHost for Game {
        fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
            crate::units::host_fwd::with_tile(tile, crate::world::Tile::unit_snapshot).unwrap_or_default()
        }

        fn insurance_notice(&mut self, _unit: u64, player: u64, text: &[u8]) {
            use crate::units::player::PlayerQuery;
            struct Recipient;
            impl PlayerQuery for Recipient {
                type Output = (Option<[f32; 3]>, std::sync::Arc<crate::world::game_hooks::SharedWorld>);
                fn read(self, world: &crate::World, player: u64) -> Self::Output {
                    let colour =
                        world.player_by_handle(player).map(|p| crate::world::PlayerView::from_player(p).color());
                    (colour, world.shared.clone())
                }
            }
            let (colour, assets) = Recipient.query(player);
            if let Some(colour) = colour {
                assets.ui.post_chat(crate::world::ui_posts::ChatMessage::insurance(colour, text));
            }
            let catalog = &assets.sounds;
            let sound = catalog.handle(crate::game_ids::EESoundID::kSoundInsuranceCollected as u32);
            if sound != 0 {
                let volume = catalog.volume(sound as u64);
                catalog.one_shot(sound, [volume, 0., 1.]);
            }
        }

        fn pm_set_location(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
            crate::units::uc_body::EditTarget::Direct(unit).set_transform(*m);
        }

        fn set_unit_transformation(&mut self, _unit: u64, target: u64, m: &[[f32; 4]; 4]) {
            crate::units::u12a_small::game::set_transformation_of(target, m, true);
        }

        fn ballistic_pitch(&mut self, unit: u64, from: [f32; 3], to: [f32; 3]) -> bool {
            let stats =
                crate::units::rec::with_unit(unit, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or(0);
            let mut pitch = 0.0f32;
            crate::units::uu_fill::game::ee_units_lf_ballistic_pitch(unit, stats, from, to, &mut pitch) != 0
        }

        fn line_blocked(&mut self, unit: u64, x: i64, y: i64) -> bool {
            let (tx, ty) = crate::units::rec::with_unit(unit, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0));
            let (mut wall, mut bx, mut by) = (0u64, 0i32, 0i32);
            crate::units::uu_adapt::ee_units_uu_line_blocked_at(tx, ty, x as i32, y as i32, &mut wall, &mut bx, &mut by)
        }

        fn unload_cargo_at(&mut self, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64 {
            crate::units::cu_cargo::unload_cargo_at(self, unit, index as u32 as i64, location)
        }

        fn unload_cargo_at_index(&mut self, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64 {
            crate::units::cu_cargo::unload_cargo_at(self, unit, index as u32 as i64, location)
        }

        fn line_from_blocked(&mut self, units: [u64; 2]) -> bool {
            let (mut blocker, mut bx, mut by) = (0u64, 0i32, 0i32);
            crate::units::uu_line::game::ee_units_lf_line_blocked(units[1], units[0], &mut blocker, &mut bx, &mut by)
                != 0
        }

        fn scratch_ring(&mut self, unit: u64, corners: bool, out: &mut Vec<crate::units::uu_tiles::Tile>) {
            let (recording, (x, y, size)) =
                crate::units::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
                    let bounds = target
                        .unit()
                        .and_then(|u| {
                            let cls = target.world.class(u.unit.mUnitClass?)?;
                            Some((u.rts.mTileX, u.rts.mTileY, cls.fields.mTileSize))
                        })
                        .unwrap_or_default();
                    (target.world.shared.recording.clone(), bounds)
                });
            *out = if corners {
                crate::units::uu_ffi::ring_corners(Some(&recording), 0, x, y, size, size, true)
            } else {
                crate::units::uu_ffi::square_ring(Some(&recording), x, y, size, size, true)
            };
        }
    }

    /// Safe typed `UnloadCargoAt(index, location)` entry point.
    pub fn unload_cargo_at_matrix(unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64 {
        crate::units::cu_cargo::unload_cargo_at(&mut Game::default(), unit, index as u32 as i64, location)
    }

    /// Safe typed `UnloadCargoByID(id, location)` entry point.
    pub fn unload_cargo_by_id_matrix(unit: u64, id: i64, location: &[[f32; 4]; 4]) -> u64 {
        crate::units::cu_world::unload_cargo_by_id(&mut Game::default(), unit, id, location)
    }

    /// Removing the built flag does not update sight, load buttons or send local input.
    pub fn clear_built(unit: u64) {
        clear_built_parts(&mut Game::default(), unit);
    }

    pub(in crate::units) fn complete_space(unit: u64) {
        set_built_with(&mut Game::default(), unit, false, true, |_, order| order.source.farms.replant(order.id));
    }

    /// Complete the unit using the initiating command's synchronous local input.
    pub fn set_built_with_input(
        unit: u64,
        built: bool,
        update_sight: bool,
        load_buttons: bool,
        mut input: impl FnMut(u32),
    ) {
        if built {
            set_built_with(&mut Game::default(), unit, update_sight, load_buttons, |_, order| input(order.id));
        } else {
            clear_built(unit);
        }
    }
}

#[cfg(test)]
#[path = "cu_recorder.rs"]
mod recorder;

#[cfg(test)]
#[path = "cu_body_tests.rs"]
mod tests;
