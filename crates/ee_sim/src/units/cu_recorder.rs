//! Adapt typed service calls to the test fixtures' ordered traces and scripted answers.
use super::{CuHost, UnitActions, UnitProperties, UnitServices};
use crate::units::cu_records::Trace;

impl<H: CuHost + ?Sized> UnitProperties for H {
    fn keep_strongest(&mut self, unit: u64) {
        self.record(Trace::KeepStrongest, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn release_container(&mut self, unit: u64) {
        self.record(Trace::ReleaseContainer, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn held_clear_holder(&mut self, unit: u64, index: i64) {
        self.record(Trace::HeldClearHolder, unit, 0, index, 0, &mut [0.0; 4]);
    }
    fn held_dereference(&mut self, unit: u64, index: i64) {
        self.record(Trace::HeldDereference, unit, 0, index, 0, &mut [0.0; 4]);
    }
    fn build_target_dereference(&mut self, unit: u64, index: i64) {
        self.record(Trace::BuildTargetDereference, unit, 0, index, 0, &mut [0.0; 4]);
    }
    fn build_queue(&mut self, unit: u64, step: crate::units::cu_world::BuildQueueStep) -> Option<u64> {
        use crate::units::cu_records::{Change, Field, Query};
        use crate::units::cu_world::BuildQueueStep;
        match step {
            BuildQueueStep::Start => {}
            BuildQueueStep::ResetProduction => {
                self.write_record(unit, Change::Field(Field::ClearQueue));
            }
            BuildQueueStep::RemoveFront => {
                self.write_record(unit, Change::Field(Field::RemoveTarget(0)));
            }
        }
        if self.read_record(unit, Query::TargetCount) == 0 {
            self.write_record(unit, Change::Field(Field::ClearShiftQueued));
            None
        } else {
            // The recorder identifies the front by its owner, without a target read.
            Some(0)
        }
    }
    fn citizen_front_dereference(&mut self, unit: u64, _target: u64) {
        self.record(Trace::CitizenFrontDereference, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn cargo_dereference_at(&mut self, unit: u64, index: i64) {
        self.record(Trace::CargoDereferenceAt, unit, 0, index, 0, &mut [0.0; 4]);
    }
    fn first_queue_len(&mut self, unit: u64) -> usize {
        self.record(Trace::FirstQueueLen, unit, 0, 0, 0, &mut [0.0; 4]) as usize
    }
    fn queue_front_goal(&mut self, unit: u64, queue: usize) -> u64 {
        self.record(Trace::QueueFrontGoal, unit, 0, queue as i64, 0, &mut [0.0; 4]) as u64
    }
    fn queue_goal_count(&mut self, unit: u64, queue: usize) -> usize {
        self.record(Trace::QueueGoalCount, unit, 0, queue as i64, 0, &mut [0.0; 4]) as usize
    }
    fn unit_goal_count(&mut self, other: u64, queue: usize) -> usize {
        self.record(Trace::UnitGoalCount, 0, other, queue as i64, 0, &mut [0.0; 4]) as usize
    }
    fn queue_goal_at(&mut self, unit: u64, slot: (usize, usize)) -> u64 {
        let (queue, index) = slot;
        self.record(Trace::QueueGoalAt, unit, 0, queue as i64, index as i64, &mut [0.0; 4]) as u64
    }
    fn unit_goal_at(&mut self, other: u64, slot: (usize, usize)) -> u64 {
        let (queue, index) = slot;
        self.record(Trace::UnitGoalAt, 0, other, queue as i64, index as i64, &mut [0.0; 4]) as u64
    }
    fn goal_changed(&mut self, unit: u64, goal: u64, slot: (usize, usize)) -> bool {
        let (queue, index) = slot;
        self.record(Trace::GoalChanged, unit, goal, queue as i64, index as i64, &mut [0.0; 4]) != 0
    }
    fn stats_area_template(&mut self, unit: u64, index: usize) -> Option<super::AreaTemplate> {
        super::AreaTemplate::recorded(
            self.record(Trace::StatsAreaTemplate, unit, 0, index as i64, 0, &mut [0.0; 4]) as i32 as i64
        )
    }
    fn model_start_frame(&mut self, graphic: &super::AnimationModel, part: i64) -> i32 {
        self.record(Trace::ModelStartFrame, 0, graphic.handle, part, 0, &mut [0.0; 4]) as i32
    }
    fn model_last_frame(&mut self, graphic: &super::AnimationModel, part: i64) -> i32 {
        self.record(Trace::ModelLastFrame, 0, graphic.handle, part, 0, &mut [0.0; 4]) as i32
    }
    fn model_sound1_frame(&mut self, graphic: &super::AnimationModel, part: i64) -> u32 {
        self.record(Trace::ModelSound1Frame, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u32
    }
    fn model_sound2_frame(&mut self, graphic: &super::AnimationModel, part: i64) -> u32 {
        self.record(Trace::ModelSound2Frame, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u32
    }
    fn graphic_start_frame(&mut self, graphic: &super::AnimationModel, part: i64) -> u32 {
        self.record(Trace::GraphicStartFrame, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u32
    }
    fn graphic_frame_count(&mut self, graphic: &super::AnimationModel, part: i64) -> u32 {
        self.record(Trace::GraphicFrameCount, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u32
    }
    fn graphic_last_frame(&mut self, graphic: &super::AnimationModel, part: i64) -> u32 {
        self.record(Trace::GraphicLastFrame, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u32
    }
    fn refund_total(&mut self, player: u64, index: i64) -> i32 {
        self.record(Trace::RefundTotal, 0, player, index, 0, &mut [0.0; 4]) as i32
    }
    fn resource(&mut self, player: u64, index: i64) -> i32 {
        self.record(Trace::Resource, 0, player, index, 0, &mut [0.0; 4]) as i32
    }
    fn set_refund_total(&mut self, player: u64, refund: (i64, i64)) {
        let (index, total) = refund;
        self.record(Trace::SetRefundTotal, 0, player, index, total, &mut [0.0; 4]);
    }
    fn add_contact(&mut self, owner: u64, other: u64) {
        self.record(Trace::AddContact, 0, owner, other as i64, 0, &mut [0.0; 4]);
    }
    fn replace_cargo_with_this(&mut self, unit: u64, replacement: (u64, u64)) {
        let (container, other) = replacement;
        self.record(Trace::ReplaceCargoWithThis, unit, container, other as i64, 0, &mut [0.0; 4]);
    }
    fn unit_start_action(&mut self, other: u64, action: i64) {
        self.record(Trace::UnitStartAction, 0, other, action, 0, &mut [0.0; 4]);
    }
    fn part_atc_add_airport(&mut self, part: u64, controller: (u64, i64)) {
        let (player, traffic) = controller;
        self.record(Trace::PartAtcAddAirport, 0, part, player as i64, traffic, &mut [0.0; 4]);
    }
    fn cargo_added(&mut self, unit: u64, cargo: u64, flag: bool) {
        self.record(Trace::CargoAdded, unit, cargo, i64::from(flag), 0, &mut [0.0; 4]);
    }
    fn cargo_removed(&mut self, unit: u64, cargo: u64) {
        self.record(Trace::CargoRemoved, unit, cargo, 0, 0, &mut [0.0; 4]);
    }
    fn cargo_unloaded(&mut self, unit: u64, cargo: u64) {
        self.record(Trace::CargoUnloaded, unit, cargo, 0, 0, &mut [0.0; 4]);
    }
    fn map_tile(&mut self, x: i64, y: i64) -> u64 {
        self.record(Trace::MapTile, 0, 0, x, y, &mut [0.0; 4]) as u64
    }
    fn can_stand_on(&mut self, unit: u64, tile: (i64, i64)) -> bool {
        let (x, y) = tile;
        self.record(Trace::CanStandOn, unit, 0, x, y, &mut [0.0; 4]) != 0
    }
    fn move_to_tile(&mut self, unit: u64, tile: (i32, i32)) {
        let (x, y) = tile;
        self.record(Trace::MoveToTile, unit, 0, i64::from(x), i64::from(y), &mut [0.0; 4]);
    }
    fn move_to_update(&mut self, unit: u64, update: bool, tile: (i32, i32)) {
        let (x, y) = tile;
        self.record(Trace::MoveToUpdate, unit, u64::from(update), i64::from(x), i64::from(y), &mut [0.0; 4]);
    }
    fn tile_destination(&mut self, x: i64, y: i64, dest: &mut [f32; 4]) {
        self.record(Trace::TileDestination, 0, 0, x, y, dest);
    }
    fn move_to_location(&mut self, unit: u64, update: bool, point: [f32; 2]) {
        self.record(Trace::MoveToLocation, unit, 0, i64::from(update), 0, &mut [point[0], point[1], 0.0, 0.0]);
    }

    fn command_type(&mut self, unit: u64) -> u32 {
        self.record(Trace::CommandType, unit, 0, 0, 0, &mut [0.0; 4]) as u32
    }
    fn unit_tile(&mut self, unit: u64) -> u64 {
        self.record(Trace::UnitTile, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }
    fn goal_queue_count(&mut self, unit: u64) -> usize {
        self.record(Trace::GoalQueueCount, unit, 0, 0, 0, &mut [0.0; 4]) as usize
    }
    fn hold_peer(&mut self, unit: u64, other: u64) {
        self.record(Trace::HoldPeer, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn create_death_unit(&mut self, unit: u64) {
        self.record(Trace::CreateDeathUnit, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn start_action(&mut self, unit: u64, action: i64) {
        self.record(Trace::StartAction, unit, 0, action, 0, &mut [0.0; 4]);
    }
    fn play_effect(&mut self, unit: u64, technology: i64) {
        self.record(Trace::PlayEffect, unit, 0, technology, 0, &mut [0.0; 4]);
    }
    fn clear_goals(&mut self, unit: u64) {
        self.record(Trace::ClearGoals, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn update_jit(&mut self, unit: u64) {
        self.record(Trace::UpdateJit, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn kill_cargo(&mut self, unit: u64) {
        self.record(Trace::KillCargo, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn cancel_queued_production(&mut self, unit: u64) {
        self.record(Trace::CancelQueuedProduction, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn release_fire_effect(&mut self, unit: u64) {
        self.record(Trace::ReleaseFireEffect, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn release_conversion_effect(&mut self, unit: u64) {
        self.record(Trace::ReleaseConversionEffect, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn update_camouflage(&mut self, unit: u64, action: i64) {
        self.record(Trace::UpdateCamouflage, unit, 0, action, 0, &mut [0.0; 4]);
    }
    fn update_camouflage_command(&mut self, unit: u64) {
        self.record(Trace::UpdateCamouflageCommand, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn relink_inactive_part(&mut self, unit: u64, part: u64) {
        self.record(Trace::LinkPartTo, unit, part, 0, 0, &mut [0.0; 4]);
        self.record(Trace::DeactivateThis, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn add_build_target_unit(&mut self, unit: u64, target: u64) {
        self.record(Trace::AddBuildTargetUnit, unit, target, 0, 0, &mut [0.0; 4]);
    }
    fn release_cargo(&mut self, unit: u64, cargo: u64) {
        self.record(Trace::ReleaseCargo, unit, cargo, 0, 0, &mut [0.0; 4]);
    }
    fn take_off_map(&mut self, unit: u64, other: u64) {
        self.record(Trace::TakeOffMap, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn set_animation_state(&mut self, unit: u64, animation: i64) {
        self.record(Trace::SetAnimationState, unit, 0, animation, 0, &mut [0.0; 4]);
    }
    fn update_water_state_off(&mut self, unit: u64) {
        self.record(Trace::UpdateWaterStateOff, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn set_hit_points(&mut self, unit: u64, hit_points: i64) {
        self.record(Trace::SetHitPoints, unit, 0, hit_points, 0, &mut [0.0; 4]);
    }
    fn clear_gathered_resource(&mut self, unit: u64) {
        self.record(Trace::ClearGatheredResource, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn clear_goal_queue(&mut self, unit: u64, index: usize) {
        self.record(Trace::ClearGoalQueue, unit, 0, index as i64, 0, &mut [0.0; 4]);
    }
    fn pay_insurance(&mut self, unit: u64, amount: f32) {
        self.record(Trace::PayInsurance, unit, 0, i64::from(amount.to_bits()), 0, &mut [0.0; 4]);
    }
    fn copy_animation(&mut self, unit: u64, other: u64) {
        self.record(Trace::CopyAnimation, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn clear_holder(&mut self, unit: u64) {
        self.record(Trace::ClearHolder, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn set_owner(&mut self, unit: u64, owner: u64) {
        self.record(Trace::SetOwner, unit, owner, 0, 0, &mut [0.0; 4]);
    }
    fn release_heal_effect(&mut self, unit: u64) {
        self.record(Trace::ReleaseHealEffect, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn release_sound(&mut self, unit: u64) {
        self.record(Trace::ReleaseSound, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn copy_sound(&mut self, unit: u64, other: u64) {
        self.record(Trace::CopySound, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn set_animation_frame(&mut self, unit: u64, frame: i64) {
        self.record(Trace::SetAnimationFrame, unit, 0, frame, 0, &mut [0.0; 4]);
    }
    fn copy_animation_frame(&mut self, unit: u64, other: u64) {
        self.record(Trace::CopyAnimationFrame, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn patrol_remove(&mut self, unit: u64, _group: u64) {
        self.record(Trace::PatrolRemove, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn patrol_dereference(&mut self, unit: u64, _group: u64) {
        self.record(Trace::PatrolDereference, unit, 0, 0, 0, &mut [0.0; 4]);
    }

    fn atc_remove_airport(&mut self, unit: u64, traffic_type: i64) {
        self.record(Trace::AtcRemoveAirport, unit, 0, traffic_type, 0, &mut [0.0; 4]);
    }
    fn atc_remove_cargo(&mut self, unit: u64, traffic_type: i64) {
        self.record(Trace::AtcRemoveCargo, unit, 0, traffic_type, 0, &mut [0.0; 4]);
    }
    fn atc_add_airport(&mut self, unit: u64, traffic_type: i64) {
        self.record(Trace::AtcAddAirport, unit, 0, traffic_type, 0, &mut [0.0; 4]);
    }
    fn atc_clear_airport_queue(&mut self, unit: u64, queue: i64) {
        self.record(Trace::AtcClearAirportQueue, unit, 0, queue, 0, &mut [0.0; 4]);
    }
    fn approach_attach(&mut self, unit: u64) {
        self.record(Trace::ApproachAttach, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn model_frame(&mut self, unit: u64) -> u32 {
        self.record(Trace::ModelFrame, unit, 0, 0, 0, &mut [0.0; 4]) as u32
    }
    fn unit_player(&mut self, unit: u64) -> u64 {
        self.record(Trace::UnitPlayer, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }
    fn location_x(&mut self, unit: u64) -> f32 {
        f32::from_bits(self.record(Trace::LocationX, unit, 0, 0, 0, &mut [0.0; 4]) as u32)
    }
    fn location_y(&mut self, unit: u64) -> f32 {
        f32::from_bits(self.record(Trace::LocationY, unit, 0, 0, 0, &mut [0.0; 4]) as u32)
    }
    fn goal_kind_of(&mut self, unit: u64, goal: u64) -> u8 {
        self.record(Trace::GoalKindOf, unit, goal, 0, 0, &mut [0.0; 4]) as u8
    }
    fn in_reach(&mut self, unit: u64, target: u64) -> bool {
        self.record(Trace::InReach, unit, target, 0, 0, &mut [0.0; 4]) != 0
    }
    fn cloaked_enemy(&mut self, unit: u64) -> bool {
        self.record(Trace::CloakedEnemy, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn not_current_player(&mut self, unit: u64) -> bool {
        self.record(Trace::NotCurrentPlayer, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn current_player_handle(&mut self, unit: u64) -> u64 {
        self.record(Trace::CurrentPlayerHandle, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }
    fn drop_path(&mut self, unit: u64) {
        self.record(Trace::DropPath, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn drop_finished_goals(&mut self, unit: u64) {
        self.record(Trace::DropFinishedGoals, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn is_transport(&mut self, unit: u64) -> bool {
        self.record(Trace::IsTransport, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn is_air_base(&mut self, unit: u64) -> bool {
        self.record(Trace::IsAirBase, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn water_level(&mut self, unit: u64) -> Option<i8> {
        let tile = self.unit_tile(unit);
        if tile == 0 {
            return None;
        }
        let terrain = self.record(Trace::TileTerrain, unit, tile, 0, 0, &mut [0.0; 4]) as i32;
        crate::units::cu_misc::water_or_space(terrain)
            .then(|| self.record(Trace::TileLevel, unit, tile, 0, 0, &mut [0.0; 4]) as i8)
    }
    fn complex_unit(&mut self, unit: u64, other: u64) -> u64 {
        self.record(Trace::ComplexUnit, unit, other, 0, 0, &mut [0.0; 4]) as u64
    }
    fn game_time(&mut self, unit: u64) -> u32 {
        self.record(Trace::GameTime, unit, 0, 0, 0, &mut [0.0; 4]) as u32
    }
    fn unit_goal_queue_count(&mut self, unit: u64, other: u64) -> usize {
        self.record(Trace::UnitGoalQueueCount, unit, other, 0, 0, &mut [0.0; 4]) as usize
    }
    fn queued_goal(&mut self, unit: u64, index: i64) -> u64 {
        self.record(Trace::QueuedGoal, unit, 0, index, 0, &mut [0.0; 4]) as u64
    }
    fn refresh_goals(&mut self, unit: u64) {
        self.record(Trace::RefreshGoals, unit, 0, 0, 0, &mut [0.0; 4]);
        self.record(Trace::RefreshActiveGoal, unit, 0, 0, 0, &mut [0.0; 4]);
    }
}

impl<H: CuHost + ?Sized> UnitServices for H {
    fn edit_unit(&mut self, unit: u64, edit: crate::units::uc_body::UnitEdit) {
        use crate::units::uc_body::UnitEdit;
        let mut f = [0.0; 4];
        let (op, source, a, b) = match edit {
            UnitEdit::ModelFrame(frame) => (Trace::SetModelFrame, unit, 0, i64::from(frame)),
            UnitEdit::ModelScale(scale) => (Trace::SetModelScale, unit, 0, i64::from(scale.to_bits())),
            UnitEdit::Transform(_) => (Trace::ResetLocation, unit, 0, 0),
            UnitEdit::CopyTransform(other) => (Trace::CopyLocation, unit, other, 0),
            UnitEdit::Color(c) => {
                f = [c.red, c.green, c.blue, 0.0];
                (Trace::SetColor, unit, 0, 0)
            }
            UnitEdit::Position(x, y, z) => {
                f = [x, y, z.unwrap_or_default(), 0.0];
                (if z.is_some() { Trace::SetModelXYZ } else { Trace::SetModelXY }, unit, 0, 0)
            }

            UnitEdit::Command(command) => (Trace::ApplyCommand, unit, crate::ids::ActionHandle::opt_u64(command), 0),
            UnitEdit::NextFrame(frame) => (Trace::SetNextFrame, unit, 0, i64::from(frame)),
            UnitEdit::KeepMapPosition => (Trace::KeepMapPosition, 0, unit, 0),
            _ => panic!("unexpected complex-unit edit"),
        };
        self.record(op, source, a, b, 0, &mut f);
    }
    fn resolve_action(&mut self, unit: u64, action: i32) -> Option<crate::ids::ActionHandle> {
        crate::ids::ActionHandle::from_u64(
            self.record(Trace::SetCommand, unit, 0, i64::from(action), 0, &mut [0.0; 4]) as u64
        )
    }
    fn set_land_planet(&mut self, unit: u64) {
        let planet = self.record(Trace::LandContinent, 0, unit, 0, 0, &mut [0.0; 4]) as u16;
        self.record(Trace::UnitSetPlanet, 0, unit, i64::from(planet), 0, &mut [0.0; 4]);
    }
    fn refund_technology(&mut self, unit: u64, node: u64, fraction: f32) {
        self.record(Trace::RefundTechnology, unit, node, i64::from(fraction.to_bits()), 0, &mut [0.0; 4]);
    }
    fn part_unit_completed(&mut self, part: u64, player: u64) {
        self.record(Trace::PartUnitCompleted, 0, part, player as i64, 0, &mut [0.0; 4]);
    }
    fn player_views(&mut self, part: u64, player: i64) -> bool {
        self.record(Trace::PlayerViews, 0, part, player, 0, &mut [0.0; 4]) != 0
    }
    fn player_selected_views(&mut self, part: u64, player: i64) -> bool {
        self.record(Trace::PlayerSelectedViews, 0, part, player, 0, &mut [0.0; 4]) != 0
    }
    fn player_update_selection(&mut self, part: u64, player: i64) {
        self.record(Trace::PlayerUpdateSelection, 0, part, player, 0, &mut [0.0; 4]);
    }
    fn player_clear_selected_viewed(&mut self, part: u64, player: i64) {
        self.record(Trace::PlayerClearSelectedViewed, 0, part, player, 0, &mut [0.0; 4]);
    }
    fn set_off_map_reason(&mut self, other: u64, reason: i64) {
        self.record(Trace::SetOffMapReason, 0, other, reason, 0, &mut [0.0; 4]);
    }
    fn flies_over(&mut self, unit: u64, selected: Option<std::num::NonZeroU64>) -> bool {
        self.record(Trace::FliesOver, unit, selected.map_or(0, std::num::NonZeroU64::get), 0, 0, &mut [0.0; 4]) != 0
    }
    fn class_is_aircraft(&mut self, unit: u64, selected: Option<std::num::NonZeroU64>) -> bool {
        self.record(Trace::ClassIsAircraft, unit, selected.map_or(0, std::num::NonZeroU64::get), 0, 0, &mut [0.0; 4])
            != 0
    }
    fn transport_domains(&mut self, unit: u64) -> u8 {
        self.record(Trace::TransportDomains, unit, 0, 0, 0, &mut [0.0; 4]) as u8
    }
    fn transport_unload_range(&mut self, unit: u64) -> f32 {
        f32::from_bits(self.record(Trace::TransportUnloadRange, unit, 0, 0, 0, &mut [0.0; 4]) as u32)
    }
    fn capture_in_reach(&mut self, unit: u64, target: u64, result: (bool, i64)) {
        let (reach, before) = result;
        self.record(Trace::TCaptureInReach, unit, target, i64::from(reach), before, &mut [0.0; 4]);
    }
    fn capture_can_reach(&mut self, unit: u64, target: u64, result: bool) {
        self.record(Trace::SCaptureCanReach, unit, target, i64::from(result), 0, &mut [0.0; 4]);
    }
    fn capture_bordering(&mut self, unit: u64, target: u64, result: bool) {
        self.record(Trace::SCaptureBordering, unit, target, i64::from(result), 0, &mut [0.0; 4]);
    }
    fn sight_on(&mut self, unit: u64, tile: (i64, i64)) {
        let (x, y) = tile;
        self.record(Trace::SightOn, unit, 0, x, y, &mut [0.0; 4]);
    }
    fn sight_off(&mut self, unit: u64, tile: (i64, i64)) {
        let (x, y) = tile;
        self.record(Trace::SightOff, unit, 0, x, y, &mut [0.0; 4]);
    }
    fn kill_part(&mut self, part: u64, killed: bool) {
        self.record(Trace::KillPart, 0, part, i64::from(killed), 0, &mut [0.0; 4]);
    }
    fn kill_unit(&mut self, other: u64) {
        self.record(Trace::KillUnit, 0, other, 0, 0, &mut [0.0; 4]);
    }
    fn unit_kill(&mut self, unit: u64, flags: i64) {
        self.record(Trace::UnitKill, unit, 0, flags, 0, &mut [0.0; 4]);
    }
    fn unit_remove(&mut self, unit: u64) {
        self.record(Trace::UnitRemove, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn unit_load_media(&mut self, unit: u64, foundation: bool) {
        self.record(Trace::UnitLoadMedia, unit, 0, i64::from(foundation), 0, &mut [0.0; 4]);
    }
    fn remove_cloak_effect(&mut self, unit: u64) {
        self.record(Trace::RemoveCloakEffect, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn random_point_ahead(&mut self, unit: u64, point: &mut [f32; 4]) -> bool {
        self.record(Trace::RandomPointAhead, unit, 0, 0, 0, point) != 0
    }
    fn part_set_away(&mut self, part: u64) {
        self.record(Trace::PartSetAway, 0, part, 0, 0, &mut [0.0; 4]);
    }
    fn in_reach_of(&mut self, unit: u64, other: u64) -> bool {
        self.record(Trace::InReachOf, unit, other, 0, 0, &mut [0.0; 4]) != 0
    }
    fn get_position(&mut self, unit: u64, position: &mut [f32; 4]) {
        self.record(Trace::GetPosition, unit, 0, 0, 0, position);
    }
    fn distance_squared_to_tile(&mut self, unit: u64, tile: (i64, i64)) -> f32 {
        let (x, y) = tile;
        f32::from_bits(self.record(Trace::DistanceSquaredToTile, unit, 0, x, y, &mut [0.0; 4]) as u32)
    }
    fn unit_container_dereference(&mut self, other: u64) {
        self.record(Trace::UnitContainerDereference, 0, other, 0, 0, &mut [0.0; 4]);
    }
    fn holder_release(&mut self, unit: u64) {
        self.record(Trace::HolderRelease, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn unit_init(&mut self, unit: u64, identity: (u64, i64)) {
        let (kind, player) = identity;
        self.record(Trace::UnitInit, unit, kind, player, 0, &mut [0.0; 4]);
    }
    fn unit_checksum(&mut self, flags: i64) -> i32 {
        self.record(Trace::UnitChecksum, 0, 0, flags, 0, &mut [0.0; 4]) as i32
    }
    fn sound_parameters(&mut self, unit: u64, sound: u64, parameters: &mut [f32; 4]) {
        self.record(Trace::SoundParameters, unit, sound, 0, 0, parameters);
    }
    fn has_swim_animation(&mut self, unit: u64) -> bool {
        self.record(Trace::HasSwimAnimation, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn is_swimming(&mut self, unit: u64) -> bool {
        self.record(Trace::IsSwimming, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn fanaticism_period(&mut self) -> i32 {
        self.record(Trace::FanaticismPeriod, 0, 0, 0, 0, &mut [0.0; 4]) as i32
    }
    fn fanaticism_param(&mut self, index: i64) -> f32 {
        f32::from_bits(self.record(Trace::FanaticismParam, 0, 0, index, 0, &mut [0.0; 4]) as u32)
    }

    fn reference_other(&mut self, unit: u64, other: u64) {
        self.record(Trace::ReferenceOther, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn clear_references(&mut self, unit: u64) {
        self.record(Trace::ClearReferences, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn reset_complex(&mut self, unit: u64) {
        self.record(Trace::ResetComplex, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn free_node(&mut self, unit: u64) {
        self.record(Trace::FreeNode, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn reset_rts(&mut self, unit: u64) {
        self.record(Trace::ResetRts, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn generated_count(&mut self, unit: u64) -> usize {
        self.record(Trace::GeneratedCount, unit, 0, 0, 0, &mut [0.0; 4]) as usize
    }
    fn reset_unit(&mut self, unit: u64) {
        self.record(Trace::ResetUnit, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn action_changed(&mut self, unit: u64) {
        self.record(Trace::ActionChanged, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn unit_action_changed(&mut self, unit: u64, other: u64) {
        self.record(Trace::UnitActionChanged, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn unit_copy_from(&mut self, unit: u64, other: u64) {
        self.record(Trace::UnitCopyFrom, unit, other, 0, 0, &mut [0.0; 4]);
    }

    fn unit_taken(&mut self, unit: u64, suppress: bool) {
        self.record(Trace::UnitTaken, unit, 0, i64::from(suppress), 0, &mut [0.0; 4]);
    }
    fn update_free_unit_power(&mut self, unit: u64, player: u64) {
        self.record(Trace::UpdateFreeUnitPower, unit, player, 0, 0, &mut [0.0; 4]);
    }
    fn can_produce(&mut self, unit: u64, technology: i64) -> bool {
        self.record(Trace::CanProduce, unit, 0, technology, 0, &mut [0.0; 4]) != 0
    }
    fn pay(&mut self, unit: u64, node: u64) {
        self.record(Trace::Pay, unit, node, 0, 0, &mut [0.0; 4]);
    }
    fn can_afford(&mut self, unit: u64, node: u64) -> bool {
        self.record(Trace::CanAfford, unit, node, 0, 0, &mut [0.0; 4]) != 0
    }
    fn hero_count(&mut self, unit: u64) -> i32 {
        self.record(Trace::HeroCount, unit, 0, 0, 0, &mut [0.0; 4]) as i32
    }
    fn part_owner(&mut self, unit: u64, part: u64) -> u64 {
        self.record(Trace::PartOwner, unit, part, 0, 0, &mut [0.0; 4]) as u64
    }
    fn off_map_info(&mut self, unit: u64, cargo: u64) -> u64 {
        self.record(Trace::OffMapInfo, unit, cargo, 0, 0, &mut [0.0; 4]) as u64
    }
    fn deselect(&mut self, unit: u64, part: u64) {
        self.record(Trace::Deselect, unit, part, 0, 0, &mut [0.0; 4]);
    }
    fn is_land_building(&mut self, unit: u64) -> bool {
        self.record(Trace::IsLandBuilding, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn part_is_land_building(&mut self, unit: u64, part: u64) -> bool {
        self.record(Trace::PartIsLandBuilding, unit, part, 0, 0, &mut [0.0; 4]) != 0
    }
    fn affecting_count(&mut self, unit: u64) -> usize {
        self.record(Trace::AffectingCount, unit, 0, 0, 0, &mut [0.0; 4]) as usize
    }

    fn transport_class(&mut self, unit: u64) -> u64 {
        self.record(Trace::TransportClass, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }
    fn transport_has_room(&mut self, unit: u64, check: crate::units::cu_cargo::RoomCheck) -> bool {
        self.record(Trace::TransportHasRoom, unit, check.complex, 0, 0, &mut [0.0; 4]) != 0
    }
    fn show_local_refund(&mut self, unit: u64) -> Option<u64> {
        let player = self.unit_player(unit);
        if player != self.current_player_handle(unit) {
            return None;
        }
        self.record(Trace::DisbandEffect, unit, 0, 0, 0, &mut [0.0; 4]);
        Some(player)
    }
    fn show_teleport_arrival(&mut self, unit: u64, cargo: u64) {
        use crate::units::cu_records::{ClassField, Query};
        if self.read_record(unit, Query::Class(ClassField::UnitType)) == crate::units::cu_cargo::UNIT_TYPE_TELEPORTER {
            self.record(Trace::TeleportInEffect, unit, cargo, 0, 0, &mut [0.0; 4]);
        }
    }
    fn reference_unit(&mut self, unit: u64) {
        self.record(Trace::ReferenceUnit, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn sight_on_here(&mut self, unit: u64) {
        self.record(Trace::SightOnHere, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn part_sight_off(&mut self, unit: u64, part: u64) {
        self.record(Trace::PartSightOff, unit, part, 0, 0, &mut [0.0; 4]);
    }
    fn part_sight_on(&mut self, unit: u64, part: u64) {
        self.record(Trace::PartSightOn, unit, part, 0, 0, &mut [0.0; 4]);
    }
    fn other_is_foundation(&mut self, unit: u64, other: u64) -> bool {
        self.record(Trace::OtherIsFoundation, unit, other, 0, 0, &mut [0.0; 4]) != 0
    }
    fn add_dead_statistic(&mut self, unit: u64) -> i32 {
        self.record(Trace::AddDeadStatistic, unit, 0, 0, 0, &mut [0.0; 4]) as i32
    }
    fn unit_dead_statistic(&mut self, unit: u64, cargo: u64) -> i32 {
        self.record(Trace::UnitDeadStatistic, unit, cargo, 0, 0, &mut [0.0; 4]) as i32
    }
    fn dereference(&mut self, unit: u64, other: u64) {
        self.record(Trace::Dereference, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn unit_free_node(&mut self, unit: u64) {
        self.record(Trace::UnitFreeNode, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn floor_coordinate(&mut self, unit: u64, value: f32) -> i32 {
        self.record(Trace::FloorCoordinate, unit, 0, i64::from(value.to_bits()), 0, &mut [0.0; 4]) as i32
    }
    fn float_to_long(&mut self, unit: u64, value: f32) -> i32 {
        self.record(Trace::FloatToLong, unit, 0, i64::from(value.to_bits()), 0, &mut [0.0; 4]) as i32
    }
}

impl<H: CuHost + ?Sized> UnitActions for H {
    fn set_scaled_model(&mut self, unit: u64, model: u64) {
        self.record(Trace::SetPlacedModel, unit, model, 0, 0, &mut [0.0; 4]);
        self.record(Trace::SetTileScale, unit, 0, 0, 0, &mut [0.; 4]);
    }
    fn dereference_sound(&mut self, unit: u64) {
        self.record(Trace::DereferenceSound, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn reference_sound(&mut self, unit: u64) {
        self.record(Trace::ReferenceSound, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn stop_sound(&mut self, unit: u64, unless_looping: bool) {
        self.record(Trace::StopSound, unit, 0, i64::from(unless_looping), 0, &mut [0.0; 4]);
    }
    fn play_frame_sound(&mut self, unit: u64, sound: u64, parameters: &mut [f32; 4]) {
        self.record(Trace::PlayFrameSound, unit, sound, 0, 0, parameters);
    }
    fn clear_model(&mut self, unit: u64) {
        self.record(Trace::ClearModel, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn area_effect_radius(&mut self, unit: u64, index: usize) -> f32 {
        f32::from_bits(self.record(Trace::AreaEffectRadius, unit, 0, index as i64, 0, &mut [0.0; 4]) as u32)
    }
    fn affecting_removed_from(&mut self, unit: u64, index: usize) {
        self.record(Trace::AffectingRemovedFrom, unit, 0, index as i64, 0, &mut [0.0; 4]);
    }
    fn affecting_checksum(&mut self, unit: u64, index: usize) -> i32 {
        self.record(Trace::AffectingChecksum, unit, 0, index as i64, 0, &mut [0.0; 4]) as i32
    }
    fn area_effect_checksum(&mut self, unit: u64, index: usize) -> i32 {
        self.record(Trace::AreaEffectChecksum, unit, 0, index as i64, 0, &mut [0.0; 4]) as i32
    }
    fn unit_stats_reset(&mut self, other: u64, series: i64) {
        self.record(Trace::UnitStatsReset, 0, other, series, 0, &mut [0.0; 4]);
    }
    fn unit_stats_lower(&mut self, other: u64, series: i32) {
        self.record(Trace::UnitStatsLower, 0, other, i64::from(series), 0, &mut [0.0; 4]);
    }
    fn take_over_load(&mut self, unit: u64, other: u64) {
        self.record(Trace::TakeOverLoad, unit, other, 0, 0, &mut [0.0; 4]);
    }
    fn create_remains_unit(&mut self, unit: u64) {
        self.record(Trace::CreateRemainsUnit, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn ignore_target(&mut self, unit: u64, target: u64) {
        self.record(Trace::IgnoreTarget, unit, target, 0, 0, &mut [0.0; 4]);
    }
    fn target_ignored(&mut self, unit: u64, target: u64, check_location: bool) -> bool {
        self.record(Trace::TargetIgnored, unit, target, i64::from(check_location), 0, &mut [0.0; 4]) != 0
    }
    fn capture_ignored(&mut self, unit: u64, target: u64, ignored: bool, check_location: bool) {
        self.record(Trace::CaptureIgnored, unit, target, i64::from(ignored), i64::from(check_location), &mut [0.0; 4]);
    }
    fn can_get_to(&mut self, unit: u64, tile: (i64, i64)) -> bool {
        let (x, y) = tile;
        self.record(Trace::CanGetTo, unit, 0, x, y, &mut [0.0; 4]) != 0
    }
    fn tile_continent_non_space(&mut self, x: i64, y: i64) -> u16 {
        self.record(Trace::TileContinentNonSpace, 0, 0, x, y, &mut [0.0; 4]) as u16
    }
    fn continent_id(&mut self, x: i64, y: i64) -> u16 {
        self.record(Trace::ContinentId, 0, 0, x, y, &mut [0.0; 4]) as u16
    }
    fn release_gatherer(&mut self, unit: u64) -> Option<u64> {
        use crate::units::cu_records::Query;
        if self.read_record(unit, Query::Gathered) == 0 {
            return None;
        }
        self.record(Trace::SetGathering, unit, 0, 0, 0, &mut [0.; 4]);
        Some(
            if self.read_record(unit, Query::GatheredValid) != 0
                && self.read_record(unit, Query::HasCommand) != 0
                && self.command_type(unit) != crate::units::cu_misc::ACTION_WAIT_FOR_OPEN_POSITION
            {
                self.record(Trace::WaitingGatherer, unit, 0, 0, 0, &mut [0.; 4]) as u64
            } else {
                0
            },
        )
    }
    fn append_goal_copy(&mut self, unit: u64, entry: crate::units::goals::QueueEntry) {
        let crate::units::goals::QueueEntry { goal, index: queue } = entry;
        self.record(Trace::QueuePushGoal, unit, goal, queue as i64, 0, &mut [0.0; 4]);
        self.record(Trace::GoalSetQueueOwner, unit, goal, queue as i64, 0, &mut [0.0; 4]);
    }
    fn queue_goal(&mut self, unit: u64, entry: (u64, i64)) {
        let (goal, queue) = entry;
        self.record(Trace::QueueGoal, unit, goal, queue, 0, &mut [0.0; 4]);
    }
    fn next_waypoint_point(&mut self, unit: u64, point: &mut [f32; 4]) {
        self.record(Trace::NextWaypointPoint, unit, 0, 0, 0, point);
    }
    fn set_goal(&mut self, unit: u64, goal: u64, options: (bool, i64)) {
        let (keep, queue) = options;
        self.record(Trace::SetGoal, unit, goal, i64::from(keep), queue, &mut [0.0; 4]);
    }
    fn flee_goal(&mut self, unit: u64, point: &mut [f32; 4]) {
        self.record(Trace::FleeGoal, unit, 0, 0, 0, point);
    }
    fn new_location_goal(&mut self, point: [f32; 2]) -> u64 {
        self.record(Trace::NewLocationGoal, 0, 0, 0, 0, &mut [point[0], point[1], 0.0, 0.0]) as u64
    }
    fn ground_target(&mut self, target: u64, vertical: bool) -> f32 {
        f32::from_bits(self.record(Trace::GroundTarget, 0, target, i64::from(vertical), 0, &mut [0.0; 4]) as u32)
    }
    fn goal_replace(&mut self, unit: u64, goal: u64, replacement: (u64, u64)) {
        let (old, new) = replacement;
        self.record(Trace::GoalReplace, unit, goal, old as i64, new as i64, &mut [0.0; 4]);
    }
    fn goal_checksum(&mut self, unit: u64, slot: (usize, usize)) -> i32 {
        let (queue, index) = slot;
        self.record(Trace::GoalChecksum, unit, 0, queue as i64, index as i64, &mut [0.0; 4]) as i32
    }
    fn move_sight_circle(&mut self, unit: u64, path: &mut [f32; 4]) {
        self.record(Trace::MoveSightCircle, unit, 0, 0, 0, path);
    }
    fn show_on_minimap(&mut self, unit: u64) {
        self.record(Trace::ShowOnMinimap, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn start_gathering(&mut self, unit: u64, resource: u64) {
        use crate::units::cu_records::{Change, Link};
        self.write_record(unit, Change::Link(Link::GatheredResource, resource));
        self.reference_other(unit, resource);
        self.record(Trace::SetGathering, unit, 0, 1, 0, &mut [0.0; 4]);
    }
    fn unload_buttons(&mut self, unit: u64) {
        self.record(Trace::UnloadButtons, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn load_buttons(&mut self, unit: u64) {
        self.record(Trace::LoadButtons, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn part_load_buttons(&mut self, part: u64) {
        self.record(Trace::PartLoadButtons, 0, part, 0, 0, &mut [0.0; 4]);
    }
    fn set_animation_model(&mut self, unit: u64, frame: u32) {
        self.record(Trace::SetAnimationModel, unit, 0, 0, 0, &mut [0.0; 4]);
        self.edit_unit(unit, crate::units::uc_body::UnitEdit::ModelFrame(frame));
    }
    fn set_part_model(&mut self, unit: u64, graphic_part: (u64, i64), frame: u32, paused: bool) {
        let (graphic, part) = graphic_part;
        self.record(Trace::SetPartModel, unit, graphic, part, 0, &mut [0.0; 4]);
        self.edit_unit(unit, crate::units::uc_body::UnitEdit::ModelFrame(frame));
        use crate::units::cu_records::{Change, Field};
        self.write_record(unit, Change::Field(Field::ClearAnimationTime));
        self.write_record(unit, Change::Field(Field::PauseAnimation(paused)));
    }
    fn model_sound1(&mut self, graphic: &super::AnimationModel, part: i64) -> u64 {
        self.record(Trace::ModelSound1, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u64
    }
    fn model_sound2(&mut self, graphic: &super::AnimationModel, part: i64) -> u64 {
        self.record(Trace::ModelSound2, 0, graphic.handle, part, 0, &mut [0.0; 4]) as u64
    }
    fn set_foundation_model(&mut self, unit: u64) {
        self.record(Trace::SetFoundationModel, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn set_graphic_model(&mut self, unit: u64, graphic: u64) {
        self.record(Trace::SetGraphicModel, unit, graphic, 0, 0, &mut [0.0; 4]);
    }

    fn clear_effects(&mut self, unit: u64, list: crate::tech::area_effect::UnitEffectList) {
        use crate::tech::area_effect::UnitEffectList;
        let op = match list {
            UnitEffectList::Generated => Trace::ClearGenerated,
            UnitEffectList::Affecting => Trace::ClearAffecting,
        };
        self.record(op, 0, unit, 0, 0, &mut [0.; 4]);
    }
    fn set_height_at_point(&mut self, unit: u64, p: [f32; 3]) {
        self.record(Trace::SetHeightAtPoint, unit, 0, 0, 0, &mut [p[0], p[1], p[2], 0.]);
    }
    fn start_fanaticism(&mut self, unit: u64) {
        self.record(Trace::StartFanaticism, unit, 0, 0, 0, &mut [0.; 4]);
    }
    fn initialize_collision(&mut self, unit: u64, class: u64) {
        self.record(Trace::InitializeCollision, unit, class, 0, 0, &mut [0.; 4]);
    }

    fn world_can_reach(&mut self, unit: u64, target: u64) -> bool {
        self.record(Trace::WorldCanReach, unit, target, 0, 0, &mut [0.0; 4]) != 0
    }
    fn world_bordering(&mut self, unit: u64, target: u64) -> bool {
        self.record(Trace::WorldBordering, unit, target, 0, 0, &mut [0.0; 4]) != 0
    }

    fn has_camouflage(&mut self, unit: u64) -> bool {
        self.record(Trace::HasCamouflage, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn camouflage_set(&mut self, unit: u64) -> u64 {
        self.record(Trace::CamouflageSet, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }

    fn model(&mut self, unit: u64) -> super::AnimationModel {
        super::AnimationModel { handle: self.record(Trace::Model, unit, 0, 0, 0, &mut [0.0; 4]) as u64 }
    }
    fn has_insurance(&mut self, unit: u64) -> bool {
        self.record(Trace::HasInsurance, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn has_paratroopers(&mut self, unit: u64) -> bool {
        self.record(Trace::HasParatroopers, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn camouflage_timing2(&mut self, unit: u64) -> u32 {
        self.record(Trace::CamouflageTiming2, unit, 0, 0, 0, &mut [0.0; 4]) as u32
    }
    fn camouflage_timing(&mut self, unit: u64) -> u32 {
        self.record(Trace::CamouflageTiming, unit, 0, 0, 0, &mut [0.0; 4]) as u32
    }
    fn reset_statistics(&mut self, unit: u64, series: i64) {
        self.record(Trace::ResetStatistics, unit, 0, series, 0, &mut [0.0; 4]);
    }
    fn lower_statistics(&mut self, unit: u64, series: i32) {
        self.record(Trace::LowerStatistics, unit, 0, i64::from(series), 0, &mut [0.0; 4]);
    }
    fn notice_if_selected(&mut self, unit: u64, passenger: u64) {
        if self.unit_player(unit) != self.current_player_handle(unit) {
            return;
        }
        let mut active = |other| self.record(Trace::ActiveGroupHas, unit, other, 0, 0, &mut [0.0; 4]) != 0;
        if active(unit) || (passenger != 0 && active(passenger)) {
            self.record(Trace::PostProductionUpdate, unit, 0, 0, 0, &mut [0.0; 4]);
        }
    }
    fn post_unload_technology(&mut self, unit: u64) {
        self.record(Trace::PostUnloadTechnology, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn post_load_technology(&mut self, unit: u64, technology: i64) {
        self.record(Trace::PostLoadTechnology, unit, 0, technology, 0, &mut [0.0; 4]);
    }
    fn continent_category(&mut self, unit: u64, continent: u64) -> u8 {
        self.record(Trace::ContinentCategory, unit, continent, 0, 0, &mut [0.0; 4]) as u8
    }
    fn continent_by_id(&mut self, unit: u64, continent: u16) -> u64 {
        self.record(Trace::ContinentById, unit, 0, i64::from(continent), 0, &mut [0.0; 4]) as u64
    }
    fn fanaticism_cost(&mut self, unit: u64) -> f32 {
        f32::from_bits(self.record(Trace::FanaticismCost, unit, 0, 0, 0, &mut [0.0; 4]) as u32)
    }
    fn reload_range(&mut self, unit: u64) -> (f32, f32) {
        (
            f32::from_bits(self.record(Trace::ReloadRange, unit, 0, 0, 0, &mut [0.0; 4]) as u32),
            f32::from_bits(self.record(Trace::ReloadRange, unit, 0, 1, 0, &mut [0.0; 4]) as u32),
        )
    }
    fn unload_failed_text(&mut self, unit: u64) -> i32 {
        self.record(Trace::UnloadFailedText, unit, 0, 0, 0, &mut [0.0; 4]) as i32
    }
    fn capture_ignore(&mut self, unit: u64, target: u64) {
        self.record(Trace::CaptureIgnore, unit, target, 0, 0, &mut [0.0; 4]);
    }
    fn continent_non_space(&mut self, unit: u64) -> u16 {
        self.record(Trace::ContinentNonSpace, unit, 0, 0, 0, &mut [0.0; 4]) as u16
    }
    fn continent_at(&mut self, unit: u64, other: u64) -> u64 {
        self.record(Trace::ContinentAt, unit, other, 0, 0, &mut [0.0; 4]) as u64
    }
    fn map_size(&mut self, unit: u64, axis: i64) -> u32 {
        self.record(Trace::MapSize, unit, 0, axis, 0, &mut [0.0; 4]) as u32
    }
    fn is_space_map(&mut self, unit: u64) -> bool {
        self.record(Trace::IsSpaceMap, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn add_event(&mut self, unit: u64, event: i32) {
        self.record(Trace::AddEvent, unit, 0, event.into(), 0, &mut [0.0; 4]);
    }
    fn goal_queue_clear(&mut self, unit: u64, index: usize) {
        self.record(Trace::GoalQueueClear, unit, 0, index as i64, 0, &mut [0.0; 4]);
    }
    fn queue_pop_front_goal(&mut self, unit: u64, index: usize) {
        self.record(Trace::QueuePopFrontGoal, unit, 0, index as i64, 0, &mut [0.0; 4]);
    }
    fn waypoint_count(&mut self, unit: u64) -> usize {
        self.record(Trace::WaypointCount, unit, 0, 0, 0, &mut [0.0; 4]) as usize
    }
    fn attack_goal_of(&mut self, unit: u64, other: u64) -> u64 {
        self.record(Trace::AttackGoalOf, unit, other, 0, 0, &mut [0.0; 4]) as u64
    }
    fn attack_target_is_this(&mut self, unit: u64, attack: u64) -> bool {
        self.record(Trace::AttackTargetIsThis, unit, attack, 0, 0, &mut [0.0; 4]) != 0
    }
    fn ground_goal_of(&mut self, unit: u64, other: u64) -> u64 {
        self.record(Trace::GroundGoalOf, unit, other, 0, 0, &mut [0.0; 4]) as u64
    }
    fn gather_goal(&mut self, unit: u64) -> u64 {
        self.record(Trace::GatherGoal, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }
    fn find_gather_spot(&mut self, unit: u64, goal: u64) -> bool {
        self.record(Trace::FindGatherSpot, unit, goal, 0, 0, &mut [0.0; 4]) != 0
    }
    fn set_unload_transport(&mut self, unit: u64, goal: u64) {
        self.record(Trace::SetUnloadTransport, unit, goal, 0, 0, &mut [0.0; 4]);
    }
    fn goal_clone(&mut self, unit: u64, goal: u64) -> u64 {
        self.record(Trace::GoalClone, unit, goal, 0, 0, &mut [0.0; 4]) as u64
    }
    fn goal_suits(&mut self, unit: u64, goal: u64) -> bool {
        self.record(Trace::GoalSuits, unit, goal, 0, 0, &mut [0.0; 4]) != 0
    }
    fn goal_start(&mut self, unit: u64, goal: u64) {
        self.record(Trace::GoalStart, unit, goal, 0, 0, &mut [0.0; 4]);
    }
    fn abandon_goal(&mut self, unit: u64, index: usize) {
        self.record(Trace::AbandonGoal, unit, 0, index as i64, 0, &mut [0.0; 4]);
    }
    fn queue_abandon_front(&mut self, unit: u64, index: usize) {
        self.record(Trace::QueueAbandonFront, unit, 0, index as i64, 0, &mut [0.0; 4]);
    }
    fn sight_ready(&mut self, unit: u64) -> bool {
        self.record(Trace::SightReady, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn install_area_effect(&mut self, unit: u64, template: super::AreaTemplate) {
        let effect = self.record(Trace::CreateAreaEffect, unit, 0, i64::from(template.index), 0, &mut [0.0; 4]) as u64;
        self.record(Trace::AddGeneratedEffect, unit, effect, 0, 0, &mut [0.; 4]);
        self.record(Trace::EffectDereference, unit, effect, 0, 0, &mut [0.0; 4]);
    }
    fn unit_model_parts(&mut self, unit: u64, other: u64) -> usize {
        self.record(Trace::UnitModelParts, unit, other, 0, 0, &mut [0.0; 4]) as usize
    }
    fn graphic_num_parts(&mut self, unit: u64, other: &super::AnimationModel) -> usize {
        self.record(Trace::GraphicNumParts, unit, other.handle, 0, 0, &mut [0.0; 4]) as usize
    }
}
